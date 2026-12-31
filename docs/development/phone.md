# The phone app

[← Back to README](../../README.md)

Swarmed's own app for a phone, Android first. It is not released: what people who find it are told
is in [phone/README.md](../../phone/README.md). These are the rules a change to it keeps to.

How to build, check and install it is in
[Building, running and checking](commands.md#the-phone-app). In "Lints, dependencies and CI" are
[the bar for Kotlin](lints-and-ci.md#kotlin) and [how Gradle is pinned](lints-and-ci.md#gradle).

## Folders

- **`phone/android/`** is the Android app: a Gradle project in Kotlin, its screens drawn with
  Jetpack Compose. It has four modules:
  - **`:app`** is the app itself: its screens, and what decides anything in Kotlin. Its package
    `hosts` keeps the hosts and the phone's keys for them, `pairing` takes a pairing from the code
    to the host's name, `list` is the list of hosts and what the user does there, `lock` is [the app
    lock](#the-app-lock), `notices` has a host send [notices](#notices) and shows them, `share`
    takes in and keeps what [other apps share](#what-other-apps-share), and `page` is all that is
    around a host's page: its files on the phone, the bridge to the host, the views and MCP apps in
    its frames, where its addresses and links lead, and the photos that the user gives it.
  - **`:rust-api`** is the Rust part as `:app` sees it, written by hand.
  - **`:rust`** is what stands behind that: it runs cargo, has the native libraries, and maps the
    code that UniFFI writes to `:rust-api`.
  - **`:rust-generated`** is that code, written anew by each build and never committed.
- **`phone/`** itself holds what is not Android's alone: the scripts behind the `pnpm phone:…`
  commands, the page for people who find the app, and the app's own changelog. An app for iOS would
  go beside the Android one, into `phone/ios/`.
- **`crates/protocol`** is what a host and the app say to each other, defined once for both, with a
  recorded example of each message.
- **`crates/phone`** is the app's side of reaching a host, of pairing with it, of asking it for what
  the page and the notices need, and of reading a push, in Rust. It knows nothing of Kotlin, so that
  the server's tests can use it, and an app for iOS could. Two programs in its `examples` are for
  [trying things out](commands.md#trying-a-pairing): one pairs as the app does, and one stands in
  for a host.
- **`crates/phone-ffi`** is the way from Kotlin to that, by
  [UniFFI](https://mozilla.github.io/uniffi-rs/), and **`crates/phone-bindgen`** is the program that
  writes the Kotlin code for it. It is a crate here so that `Cargo.lock` holds both to one version.
- **`ui/src/phone/`** holds the phone screens, which a paired browser shows on a narrow screen, and
  the app at any width (`always` in `ui/src/phoneScreens.ts`). Their rules, with those for inside
  the app, are in [The UI](ui.md#the-phone-screens). The page's side of the bridge is
  `ui/src/api/bridge.ts`.

How the crates fit together with the core and the server is in
[Architecture](../architecture.md#the-phone-app).

## Rules

- **An agent only ever makes test builds.** The real app is built, signed and installed by the
  maintainer, with [`pnpm phone:install`](commands.md#the-phone-app), which an agent never runs. Nor
  does it touch [the key](../../RELEASING.md#the-phone-apps-signing-key).
- **What only the app's user would notice goes into `phone/CHANGELOG.md`**, not into
  `CHANGELOG.md`, which becomes the notes of a release that has no app in it.
- **The app stays out of `README.md` and `docs/features.md`** until it is out.
- **Nothing in Swarmed shows the app until it is turned on or a phone is paired.** Every front end
  asks the one value in the core for that, `Core::phone_app_shown`, and none decides for itself.
- **A phone gets in by the user's yes alone.** `Core::phone_pairing_answer` is the one place that
  adds one. A front end calls it with a yes only after it showed the user the number and got their
  answer to it. What is typed or pressed before the number shows is no answer.
- **A pairing ends with what showed its code.** A front end ends it as soon as the user closes, puts
  away or quits that, and shows the code nowhere else: a window has it from the reply to its start,
  and no event ever holds it (`phone_settings.rs`).
- **What the command and Settings both say is in `phone_words.rs`,** once. Each adds only its own
  next step: a terminal names a command, and a window what to press.
- **The switch's list in Settings repeats facts of
  [SECURITY.md](../../SECURITY.md#the-phone-app-not-released)**
  (`ui/src/components/PhoneSettings.tsx`): whoever changes one changes the other.
- **What is a shell or a screen of the Mac is never served to a phone,** whatever `remote_shell`
  says: terminals, Claude Code's screens, and the tasks' browsers and devices. `Caller::shells` in
  `crates/serve/src/caller.rs` is the one place that says so, and nothing else asks the setting for
  a phone.
- **A paired phone may be in somebody else's hands.** So who asks is looked up again for each
  request, right before anything is done or given, and a new kind of request does the same
  (`crates/serve/src/phone/requests/mod.rs`).
- **The doors to files and to documents can run nothing.** They are given what they look a path up
  in, and never the desk or a command. The one off the list can do that one thing.
- **The door for pushes is the app's own to ask at,** as the one off the list is: it is in no table
  of commands, so no page and no browser gets there. What a phone registers is its own, by the key
  it has proven (`crates/serve/src/phone/requests/push.rs`).
- **A phone takes only itself off a host's list.** Which one goes is said by the key it has proven.
  So the request has nothing in it, and one that brings anything is refused
  (`crates/serve/src/phone/requests/leave.rs`). It is the app's own to ask: no page may
  (`Wants.kt`), and a browser has no such way.
- **By iroh a phone is its key, and nothing else says who asks.** `crates/phone` sends none of the
  page's headers, and the host refuses a request that brings an origin, a cookie or a token.
- **A phone listens only to its own host about where that is found,** over a link that is kept, whose
  other end has proven to be the paired one. What the host names is data all the same: `https` alone,
  eight relays at most, and never another host (`crates/phone/src/host.rs`).
- **A phone never ends up without a relay.** A list that is empty, or of which nothing can be used,
  changes nothing. A phone without a relay would find its host never again, and its user would have
  to scan a new code.
- **A new key is on the phone's disk before the code is used,** and no try to pair that fails
  changes a host that is paired (`KeptHosts.kt`), nor the file of one that this version cannot read:
  the try sets that aside and puts it back (`HostFile.kt`). So a yes the app never heard of is
  found out by the next code of that host, and nobody loses a pairing by trying for another. There is
  one exception, on Android 10 and 11: where the phone has no other host with a key and does not find
  the key in the Keystore, a try to pair that host anew makes one at once. If the old one was there
  after all, it is gone even if that try fails. The reason: its user has a host that the phone cannot
  read and wants to pair it anew, and one more question would stand between them and the only way on.
- **What the app keeps of a host only gets more fields.** The app writes back those it does not know
  (`Entry.kt`), until it forgets the host. A new format number is for a change that an older app
  would misread.
- **The app forgets a host for two reasons alone:** the host's "not paired", and the user, who
  unpairs the phone. No other failure does it, and no word that this app does not know. "Not paired"
  does it over the link that is kept and by the host's [last push](#notices), never as the phone
  pairs nor where the app calls a host [at rest](#notices). `ForgettingTest` goes through every
  failure there is. A new one keeps everything too.
- **Forgetting is one write** of the host's file, and `hosts/Gone.kt` alone says what stays in it.
  After "not paired" (`forgotten`) that is what the user knows the host by, and the key of an open
  try. After the user's unpairing (`removed`) it is no key at all, and whether there is something to
  tell. Both leave what is still to be deleted elsewhere. The user's comes before the host is asked:
  if it fails, nothing is changed and nobody is asked. All else follows from the file, at once or at
  the next start, so the app may be killed at any moment (`KeptHosts.kt`).
- **What the app keeps of a host goes from one of two places,** and whatever it keeps in the future
  does too: what is in the host's file by `hosts/Gone.kt`, and what its page left by
  `HostPages.forget`, which deletes the host's folder whole (`PageFiles.kt`) and empties its profile
  in WebView. So a new thing goes into the file, that folder or that profile, and needs no deleting
  of its own. Only its [notices](#notices) are in two places more, the push library's files and the
  screen, and what goes there follows from the host's file too. `HostPages` hears through
  `Hosts.all` that a host is gone, so also of one that is not shown, and closes its page, one that
  waits too. The pictures that the camera took are no host's: they go with the page that asked for
  them, and stay while that one waits (`TakenPhotos.kt`).
- **A host that the user removed counts nowhere** (`KnownEntries` in `Entries.kt`): it is not in the
  list, is never the one to show, and leaves its colour free. Its file goes once there is nothing to
  tell and nothing to delete any more (`Entry.isOver`).
- **The app never says that a phone is off a host's list unless the host did.** Only its answer to
  that request, or its "not paired", says so (`Phone::unpair` in `crates/phone`), and not even that
  where a try to pair was open, whose key the host may have had a yes for. After anything else, an
  older host's "not found" among it, the app says that the host may still list the phone, until the
  user has read it or pairs with that host again.
- **A host that cannot be read is not a forgotten one.** Its file may be a newer app's, or the disk
  may fail just then. So a start deletes what there is of a host elsewhere only if that host was
  forgotten or has no file at all, and nothing where the files cannot be listed
  (`Hosts.namesInUse`). The same holds for its [notices](#notices), at any time: while a file was
  not read, or the files cannot be listed, no address is given up as nobody's and no key is taken
  from the push library, and the notices of a host whose file is there stay on the screen. A push
  for an instance that none of the hosts that were read has is still not shown.
- **There is a link only while the user has the app before them, and it is not locked.** `Watch` in
  `Network.kt` is the one place that says when there is to be one and when to try at once, and
  whatever wants a link goes by that. While the user is elsewhere, or the app is
  [locked](#the-app-lock), nothing of the app runs for it: no service, no wake lock, no alarm and no
  callback of Android's. The one call that a host may get then, to hear of [another push
  address](#notices), is no link that is kept. A link that is not wanted yet begins at rest
  (`atRest` in `Phone.keep`): one that is told to rest right after it began may have called by then.
  Only a pairing goes on, since the user may be in another app to compare the number.
- **A host that is not shown is never called,** but as the user pairs with it, once as they unpair
  it, and to tell it [another push address](#notices). The call as they unpair it is given up where
  a link would rest. The one about the address is made only there, and ends as the user comes. As
  another host is shown, the phone of the one before is closed within the same `KeptHosts.alone`, so
  that there are never two with one key, there and back at once included.
- **`KnownHost.pairing` changes with a finished pairing alone,** since the app's own screen closes
  by it (`HostPages.kt`).
- **A host is not blamed for what nobody knows.** That no relay was reached, or that one takes no
  app this old, is a cause of its own (`Unreached`), and its words say nothing of the host. That the
  phone is offline is Android's to say, and no failed try's. Which of several things is said first
  is in one place (`LinkWords.kt`).
- **A version that the other side names is read as its three numbers** and nothing else
  (`shown::version` in `crates/protocol`). The app names it in sentences of its own, where a host's
  words behind the numbers would read as the app's advice.
- **Which of a host and the app has to be updated is worked out as somebody looks,** and stored
  nowhere: by `numbers::fit` in `crates/protocol`, which the app asks as `Rust.fit`. There is no copy
  of that rule in Kotlin, and where the call breaks the app says nothing of it. What it keeps is what
  the host said, its version and its protocol numbers, and when (`HostSaid.kt`).
- **Of a host that is not connected the app says what was so as it last answered,** and never that it
  is so now (`list/HostFits.kt`): the host may have been updated since.
- **No row of the list of hosts changes its height,** whatever it says. Each keeps the room for the
  longest text there is (`HowItStands`), and `ShownRowTest` tries every one on each size of phone
  and of text. A new text goes into that test, and gets shorter words if it does not fit. For the
  row of the app lock `LockRowTest` does the same, and `LockInListTest` holds that nothing else in
  the list moves by it. The row of a host's notices, on that host's own screen, keeps the room of
  all that is in `allThatTheRowSays`: a new text goes in there, and into `NoticesRowTest`. What
  comes and goes otherwise, such as the line of what a newer app would add, stands below all rows.
- **`ACCESS_NETWORK_STATE` is the app's own,** though Google's scanner brings it too: it stays in
  the manifest without the scanner.
- **Nothing of Google's scanner starts before somebody scans.** `GoogleScanner` is the one place
  that starts it, and the provider that would do it with the app is out of the manifest. Its
  uploader stays, [since Google's terms ask for that](../../phone/README.md#googles-scanner). What
  it sends and when is told in [SECURITY.md](../../SECURITY.md#the-phone-app-not-released), by a
  trial of the version that is in the app: a new version, or another option of the scanner's, needs
  a new look.
- **An agent tries the app out with [the stand-in host](commands.md#trying-a-pairing),** never with
  the user's own Swarmed. It goes over the internet, so it is given no folder but a build of the UI
  and answers that are made up: they name no person, no employer and nothing of a real project.
- **All of pairing is decided in the core** (`phone_pairing.rs`). A front end that finds itself
  deciding something about it adds that to the core instead, so that every front end pairs alike.
- **No test keeps the machine it runs on awake.** A core gets a stand-in with
  `Core::set_keep_awake_program` before a test turns `remote_keep_awake`, `keep_awake` or
  `keep_awake_while_working` on.
- **No test goes by whether somebody uses the machine it runs on.** A core gets a stand-in with
  `Core::set_ioreg_program` where a test has notices on and a window open.
- **No test and no agent sends a push to Google, or registers the app there.** The tests of
  `swarmed-serve` have a stand-in for its push service on `127.0.0.1` (`push_world.rs`), and in a
  test build the client looks up no name and reaches this computer alone. In the app only
  `PushLibrary` has Google asked for an address, and tests have another in its place
  (`SwarmedApp.pushes`). On a device, where the app is the real one, `AsksNobody` sees to that
  before the app starts, and a test there has nothing to do for it. `NoTestReachesGoogleTest` goes
  through the apps that are made for the unit tests: a new one goes into its list. What tests the
  library itself does it in `LibraryAlone`, which catches what would go on to Google, and on a
  device by `LibraryKnows`, which asks nobody. An agent who tries a build out leaves the switch for
  a host's notices off, unless the maintainer said yes to that very trial.
- **Only a break moves the protocol number.** A break is a change after which something old would be
  misread; a new field, message or request is none. Each side speaks the newest number and the one
  before, so a break never cuts an app off at once. A security hole is the one reason to drop the
  older number at once. There has been no break yet: the only number is 1. The reasons are in the
  comments of `crates/protocol/src/lib.rs`.
- **A recorded example is never edited** ([why](../../crates/protocol/recorded/README.md)). A break
  brings a new folder beside the old one.
- **A new major version of iroh comes by hand, together with a new APK**, since it does not talk to
  an older one. Its entry in `phone/CHANGELOG.md` begins with "New APK needed". How iroh moves
  otherwise is in [Lints, dependencies and CI](lints-and-ci.md#dependencies).

## The app lock

What it does is told to users in [Projects and configuration](../configuration.md#the-apps-lock),
and what it stops and does not in [SECURITY.md](../../SECURITY.md#the-phone-app-not-released). How
it works is in the comments of `lock/`. The rules:

- **One function decides whether the app is open or locked,** `decide` in `Decides.kt`, and nothing
  else does. What nobody can tell never opens it.
- **Whatever loads a page, calls a host or opens the camera goes by `AppLock.inUse`.** It says in
  one whether the user has the app before them and it is open. Two flows put together would say for
  a moment, as the user is back after a long time, that it is open still. `AddressJob` alone has a
  host called while the app is not in use, to tell it [another push address](#notices), and the
  compiler refuses that to all others (`@BeforeTheProof`). Whatever else a host is to hear waits for
  the user. `NothingBeforeTheProofTest` counts these calls too.
- **`AppLock.isInFront` says no more than that a screen is there, open or locked.** By it goes only
  what is made ready in memory: the object of the page (`HostPages.kt`). Made as the app opens, it
  would wait for the first picture, and the page would come later. Nothing has Android load WebView
  before the app is open, not even the question whether it will do (`PageOnScreen.kt`).
- **What is to open something for the user waits for the lock,** with `inUse.first { it }`, and has
  in memory until then what that is, as `Pairer.kt` does with a scanned code.
- **What runs without a screen never asks the lock, and no key of the app depends on it.** The keys
  of the hosts, of unsent text and of push addresses ask for no unlock, so nothing that becomes of
  the lock costs a pairing. The lock's own key protects nothing, and may be lost at any time
  (`UnlockKey.kt`).
- **To cover the page is not enough.** As the user comes back, Android may draw each window of the
  app but the activity's own before it tells the app that they are back. So every other one is
  hidden from when the user leaves until the app is open (`OtherWindows.kt`). A dialog, a menu or a
  popup needs nothing for that: they are found by themselves, those of WebView's among them.
- **The locked app names no host on its screen,** nor anything else of the user's. A
  [notice](#notices) does, outside the app: whether the app is locked is nothing to it.
- **Nobody but the user turns the lock off.** Tests do so in code of their own, `LockedPhone` in the
  unit tests and `LockIsOff` on a device. No extra of an intent, no flag of a build and nothing else
  in the app does it for them.
- **Whether something of a page flashes up as the user comes back is seen from outside Android
  alone.** Android's own `screenrecord` leaves windows black that the app made secure, and the
  emulator's own recording [does not](commands.md#the-phone-app). It misses pictures, so record a
  return many times. That nothing is seen proves something only once the same way has shown the
  flash in a build that was broken on purpose.

## Notices

What they are is told to users in [Projects and
configuration](../configuration.md#notices-on-a-locked-phone), and what Google, other apps and
whoever finds the phone learn by them in [SECURITY.md](../../SECURITY.md#notices-on-a-locked-phone).
What a push holds is in
[`crates/protocol/recorded/README.md`](../../crates/protocol/recorded/README.md#pushes). What waits,
and when a phone is told of it, is the host's to decide (`phone_push.rs` in the core). How the app's
side works is in the comments of `notices/`, and which part does what in that of `Notices.kt`. The
rules:

- **A push is dealt with before its broadcast is over,** in a time that counts from when that came:
  for no longer is it sure that Android lets an app run that nobody opened. `PushReceiver.kt` says
  why the library's own `PushService` will not do. A version of the library without
  `MessagingReceiver`, which the app has instead, does not build. That is on purpose: somebody has
  to settle this anew then.
- **A push starts nothing but its notice:** no page, no WebView and no link, and it never asks the
  app's lock. What it finds wrong, such as an address that is of no use any more, is only noted, and
  mended over the next link (`HearsPushes.kt`).
- **The last push has its host forgotten instead,** and shows nothing. It counts for the instance
  that it came to and for no other, which is checked again as the host is forgotten
  (`Hosts.notPaired`): the phone may have been paired anew meanwhile. What the host's folder has,
  unsent text among it, is gone before the broadcast is over, since Android may end the app after
  that (`HostPages.forgottenGo`). WebView is not loaded for it, so the page's profile goes once the
  app is opened.
- **First the screen, then the disk,** and one thing at a time for all hosts. So an app that is
  killed in between shows a notice twice rather than never, and none comes for a host whose notices
  were turned off just before. `ShowsNotices.kt` sees to both, so nothing else in the app posts a
  notice or takes one away.
- **What Google or a host is told is on the disk first** (`KeptNotices.kt`, `Step.kt`). An app that
  is killed in between would else leave a registration with Google that it knows nothing of, or take
  a dead address for a good one.
- **Another address for the same instance is only told to the host,** and Google is asked for
  nothing. What a host answers counts for the address that it was told, since the push service may
  have given another meanwhile (`Place.ifAsIn` in `Place.kt`).
- **While the user has the app before them, the link tells it. Else a job of Android's has the host
  called,** once for each host that does not know its address yet (`AddressJob.kt`). That call tells
  the address and does nothing else (`CallsAtRest`): it asks the host nothing, and what the host
  says besides changes nothing here, no relays and no "not paired". What it cannot settle stays for
  the next link, and so does everything once the job has given up.
- **A push says which host it is of by its instance alone,** a name made up at random. What comes
  for one host never touches the notices, the number or the file of another, and what comes for an
  instance that no host has is not shown (`HearsPushes.kt`).
- **An address is always asked for with the host's own key,** so that it takes pushes from that host
  alone. Without one the library would have them go through a gateway, which is somebody else's
  server (`PushLibrary.kt`).
- **Of what the push library brings into the manifest only what the app needs stays.** What it has
  for other apps that deliver pushes is taken out, and so is its search for them: one of them could
  be sent the pushes. `ManifestTest` names each part, each permission and each app searched for,
  those of every other library too. So what a new version brings fails there until somebody has
  decided about it. One that keeps the hosts' keys by other names fails in `UnifiedPushLibraryTest`,
  which has the library itself write some. What is left to look at with each new version is
  `LibraryKnows`, for the tests on a device: it writes into the library's own store by reflection,
  which a new version may break.
- **Android asks the user whether the app may show notices as they turn a host's on,** and at no
  other time (`NoticesOfHost.kt`). It is the one permission of the app's that they are asked about.
- **Each notice has two sides,** and the one for a locked phone has no name in it: of no session,
  repository, task or host (`NoticeLook.kt`). No notice has a button, and Android may add none,
  since an agent may have chosen the title, with an address or a number in it. The names in a push
  get into a notice by `NoticeWords` alone.
- **A pressed notice leads into the app by `NoticeTapped`,** which no other app reaches.
  `MainActivity` still reads no intent. What was pressed is in memory alone until the app is open,
  and only then is its host shown and its page told (`LeadsToSession.kt`). The press itself takes no
  session's notice away: the user may not get past the lock, or the host may not be reached.
- **The page only takes notices away.** It does so for its own host alone, and only by what it said
  over the link there is (`PageList.kt`): it may have been there for hours, and know nothing of what
  came meanwhile.
- **Where a host's pushes go is as secret as a key.** The address, with the key and the secret that
  go with it, is in no log, `toString`, `Debug`, exception, backup or message of the bridge, and the
  host's file has it only encrypted. The one exception known is what the push library writes into
  Android's log. That and what it keeps in files of its own is told in
  [SECURITY.md](../../SECURITY.md#notices-on-a-locked-phone), and needs a new look with each new
  version of it.
- **Of a forgotten host only what Google has still to be told is left,** by the one write that
  forgets it (`hosts/Gone.kt`). Its notices, its address and what the push library has of it go
  after that, at once or at the next start.
- **A pairing always brings a new instance,** also with a host that was not forgotten and by the
  same key (`Entry.paired`): the host may have revoked the phone meanwhile, and its last push may
  come late. Only the switch stays as it was then, by the host ID.

## What other apps share

Android's share menu leads to `ShareReceived`, which takes a share in, and `Shares` keeps it until a
page has put it into a message (`PageShare.kt`, `ui/src/phone/share.ts`) or the user drops it.

- **Any app can start a share, without the user and with whatever it likes.** So no words say that
  the user did it, in the app or on the page: "something was shared from another app". Wherever it
  can be dropped or replaced, the app says that it may not have been them.
- **A share fills a message box and does nothing else.** No code that has one in its hands sends,
  starts, answers or opens anything, and the page shows neither its text nor an image before it is
  in the box. Tests hold the list of what the page calls while it places one (`share.test.ts`): only
  what showing a conversation calls anyway, which marks it as seen and read on the host.
- **No decoder gets a byte of it before the user chose a place** (`ImageDraws.kt`). It would run in
  the app's own process, which has the keys to the hosts, and the app has no other process. So an
  image is counted and encrypted as it comes, and nothing looks at what it is: no header, no size,
  no kind. Only the declared type of the whole share is asked whether it says `image/`, to tell the
  user at once that other files are not taken. `share-take` is what the user's choice is known by.
- **Of the intent only four things are read** (`Intent.shared`): the action, the declared type, the
  text and the addresses. It is never started, passed on or logged. `MainActivity` still looks at
  none: `ShareReceived` opens it by an intent of its own.
- **An address may lead to the app's own files,** as the other app chooses it. It is refused by the
  provider's package, and what was opened again by its owner (`OthersFiles.kt`), which holds
  whatever way it was written and whoever hands it over. Nothing asks the other app for a name or a
  size.
- **Another app can keep the app waiting, and can end while it is asked.** So each image and all of
  them have a time, on threads of their own (`ImageReads.kt`), and its provider is held loosely, or
  Android would end this app with it. **Whatever is thrown while another app is asked is caught
  there, as a `Throwable`:** that it has ended comes as a `RemoteException`, which is neither an
  `IOException` nor a `RuntimeException`, and on a thread of its own it would end this app too. A
  read that waits is ended by closing what it reads from. A call that never comes back keeps its
  thread.
- **What the user presses is about one share, by its number** (`Shares.kt`). If a newer one has come
  meanwhile, nothing is replaced or dropped, and the app asks again.
- **No share goes without a word** (`Arriving.kt`), but for one that the user stopped or dropped.
  A newer one ends the one that is being read, and takes the place of a newcomer. What is said of the
  newer one then says that there was something before it. It says so too where the user has not yet
  read what became of the one before.
- **A share is there or not, whenever the app is killed** (`SharesDisk.kt`): its folder gets its
  name last and loses it first. It is known on the disk as given before the page has it. So one that
  may be in a message already says so, and none is lost.
- **It is deleted once the page says `share-placed`,** and not before the disk has the text that the
  page handed over with it. A page that ends before that keeps nothing from the next one.
- **The page gets each image at an address with a word of its own** (`ShareWords.kt`), since WebView
  does not say whether the page or a frame asks. A word is good for one request, and for none once
  another host is shown. An image that cannot be read is answered with 422, and the rest is placed.
  Any other failure means that the page may not have it any more: then it puts in nothing.
- **What the two steps hold back is an honest page alone.** The page is the host's code and could
  say `share-take` by itself. So what must not depend on it does not: only the page that the user
  sees, with the app open, is told of a share, given one or able to have one dropped (`PageShare.kt`).
  That is asked anew right before the text goes out and once an image is drawn. The words for the
  images go as the user turns away, and do not come back with them.
- **The text goes by one rule for two languages:** `crates/protocol/cases/shared-text.json` holds
  `SharedText.kt` and the core's `links.rs` to it.
- **It belongs to no host,** and nothing that forgets a host touches it.
- **No session is offered in the share menu itself.** Android would have to be told their titles.

## The host's page

How the page gets into the app is in [Architecture](../architecture.md#the-page-in-the-app). The
rules:

- **The page is the host's code, and to the app it is somebody else's.** Whatever it says is read as
  data: there is a limit to how long, how many and how much of it waits, what cannot be read is
  passed over, and nothing of it is in the log (`PageCalls.kt`).
- **The rules of the bridge are in
  [`crates/protocol/recorded/README.md`](../../crates/protocol/recorded/README.md#the-phone-apps-bridge)
  alone,** with an example of each message that the tests of both sides read. Whoever changes one
  changes `page/` and `ui/src/api/bridge.ts` with it. The host, and so the page, is updated apart
  from the app: each has to get on with an older one of the other.
- **What needs a newer app goes by a name,** in the `offers` of the app's `hello`. The page leaves
  out what is not named there.
- **The app's own screens show a page's words in one case alone:** what it says that a newer app would
  add. `plainLines` is the one rule for what of that is shown, wherever it is: words, and nothing that
  could be an address or markup (`PlainWords.kt`). Each place names the host as the one who says it,
  and keeps its words from changing the order of those beside them (`amongWords`). They are stored
  nowhere, and nothing can be pressed.
- **What a page may have is decided in five places,** each a pure function with tests of its own:
  what it may ask of the host in `Wants.kt`, what it gets at an address in `Doors.kt`, where a link
  leads in `Links.kt`, what it may have the user choose in `PhotosWanted.kt`, and what an MCP app in
  it may reach in `Reach.kt`. Each lists what goes, and all else does not. An address written in an
  unusual way is another address, and is never put right first.
- **Photos come from Android's own picker and the phone's camera app,** so the app needs no
  permission for them and asks for none (`PhotoChooser.kt`). WebView is answered exactly once,
  whatever happens, and as soon as the page that asked goes or another host is shown. Where that
  page loads itself anew the answer comes too late for WebView, which would then open nothing any
  more: so the page gets another WebView. It is given no address of the app's own but that of the
  picture that the camera just took: WebView reads whatever the app can. What the user chose comes
  back by one key for the whole activity. It belongs to the page whose host is shown, and passes to
  the next one's and back.
- **Photos are for the page's own field alone, which the app knows by a word** (`FieldWord.kt`).
  WebView does not say which frame has the user choose, and a view can open a field too. So from the
  first document in a frame on, whatever comes without the word is refused, and at once, or the
  page's own request would wait behind it (`PageLoads.photosFor`). A page that had no document yet
  needs none, since the page of an older host knows nothing of it. While a view keeps asking, WebView
  can drop the page's own field too, and tells neither the page nor the app. Another press of the plus
  helps then (`PhotoChooser.kt`).
- **A page reads the photos it gets and never writes to them** (`PhotosWanted.kt`). WebView lets it
  write to whatever `showOpenFilePicker` opened without asking anybody, so that is refused.
- **What the app's script takes from a page is still there in a frame that has nothing loaded**
  (`LeftOut.kt`), such as one that the page has just made: no script of the app's runs in it. So
  nothing rests on that script alone, and what it takes away is refused in another place as well. In
  the frames of views and MCP apps it leaves the connections from one page to another in place: the
  check goes by whether WebView refuses one.
- **No picture stays on the phone** (`TakenPhotos.kt`). A time limit goes by the clock that runs on
  while the phone sleeps, and is looked at again as the app comes back to the front. A picture that
  the running app knows nothing of goes then too: a camera can write long after it was asked.
- **The app writes nothing of a picture into the log:** no name, no address, and no text of an
  exception, which can have one in it. What WebView writes there by itself is told in `SECURITY.md`.
- **Nothing is loaded before the proxy is set** (`shutOff` in `Web.kt`, which says what that holds).
  Only `Web.open` makes a WebView for a page, and it refuses to before that. There is one proxy for
  all WebViews of the app, so only `OnlyProxy` in `WayOut.kt` sets it.
- **The app answers every request of WebView's itself** (`PageClient.kt`). It gives null, on which
  WebView asks the network, for one thing alone: what a frame asks of an origin that an MCP app
  declared, while the way there is open. It never gives a stream that waits, since a few of those
  hold up all others for good. What has to wait does so before the answer.
- **A view or an MCP app comes from the page's own host, and nothing of it stays** (`Views.kt`): not
  on the disk, not in the log, and in memory only until WebView has read it. One that does not come
  is told to the page, which has **Load again** for it.
- **Two views are under way at a time** (`Room.kt`), and each that waits holds one of WebView's
  threads, by which the page's own files come too. WebView makes more threads for that
  (crbug.com/404563944), but not at once: with 14 views at the same time the files once waited for
  2.2 seconds. The wait in line has no limit of its own, since what waits there comes by itself once
  the link is back.
- **WebView's cache is emptied as a page closes and as one is made** (`PageView.kt`). It is told to
  take nothing from there, but keeps what an MCP app was sent all the same, and Android mostly ends
  the app without closing a page.
- **A frame of the page shows a view or an MCP app, and nothing else** (`OWN_FRAMES` in `Given.kt`),
  whatever the host's policy says. Each of them can take its own frame elsewhere, and only the page's
  policy says to where. At a file of the page it would be without the policy that each view has, and
  at an origin that an app declared without anything of the app's. Where WebView goes by the list of
  each, that keeps it even from another view.
- **Of the host's headers a view gets two, and the app sees to both** (`Given.kt`): the policy, with
  the app's own beside it, and the list of what it may connect to, written anew from what the app
  read in it. A list that is missing or cannot be read becomes the one that lets nothing through.
- **The sandbox alone keeps a touch in a view from leading out:** the app opens what the page is
  asked to go to after a touch, and WebView does not say which frame was touched. In the sandbox a
  view can neither send the page elsewhere nor open a window. So the policy that the app sets always
  has `sandbox`, without `allow-popups` and `allow-top-navigation`.
- **The app takes no host at its word on what an MCP app may reach** (`Reach.kt`). It refuses by
  itself whatever the core refuses, and `crates/protocol/cases/origins.json` holds both to the same
  rule. What a name leads to is not looked up, so a declared one can lead to a machine on the
  phone's own network. Say nowhere that it cannot.
- **An MCP app has a way out as long as its host is the one that the app shows** (`WayOut.kt`):
  straight from the phone, to what its server declared. That is so too while the user has another app
  before them, or while a screen of the app's own is over the page (`Place.Behind`): what is asked for
  just then would fail, and nothing would have it asked again. Two locks open and shut together, the
  proxy's and WebView's own. The way opens before the app is given to its frame. It shuts as another
  host is shown, as the page is loaded anew and as it is closed, and opens again as its host is shown
  again. What was open before goes on until its frame is gone, since nothing in WebView ends a web
  socket or an answer that is still coming.
- **WebView's list alone shuts two ways out of a view,** a connection from one page to another and
  the lookup of a name. While an app has an origin open, that list is also all that keeps the page,
  the views and the other apps from it, since a request does not say which frame it is from. So a
  change around the list is tried on a device.
- **What an MCP app asks for says no more of the phone than Chrome does** (`PageView.kt`): neither
  its model nor its build, and the header with the app's ID is empty. A server can still tell that an
  app's WebView asks, and has the phone's IP address.
- **Each load is a page of its own,** also one that the page began itself, with an `OpenPage` and a
  `PageCalls` that no other load has. A message belongs to the load whose way back it came with
  (`PageLoads.kt`).
- **What WebView keeps, it keeps for a profile,** and each host has one of its own. One that was
  forgotten and is paired anew has a new one, and finds nothing of before (`Entry.paired`).
  `movesTo` in `PageView.kt` is the one place that puts a WebView into it, before anything else is
  done with that. What the app refuses there counts in that profile alone, and WebView says nothing
  where it was left out.
- **WebView deletes no profile that was used since the app started.** So that of a forgotten host is
  emptied once its page is closed, and deleted at the next start, before any page is shown. One that
  this start has not used goes at any time, beside pages in others: that of a host which was forgotten
  before the app was opened. Until nothing of it is left, its name stays in the host's file
  (`Web.kt`).
- **WebView can forget a profile and leave its folder,** which the next new one then gets, with all
  that is in it: it writes its list about ten seconds after a change, and a crash or an update ends
  the app before. So nothing in the app uses a profile before `Profiles.areReady`, which deletes the
  folders that are no profile's, and deletes nothing where it cannot tell (`Profiles.kt`). It tells
  by WebView's own files, whose form can change with any version: a device test fails then.
- **The renderer of a page is ended in two cases alone.** One is a page that hangs with a view or an
  MCP app in it (`Hangs.kt`): they share one thread, and the user could only end the app. The page
  that comes in its place has what was typed. The other is a host that is forgotten (`endsRenderer`,
  right before `close`). WebView may keep the renderer of a closed page for a later one, with all
  that the page said still in its memory. That of a host that is still paired is left to WebView,
  since the host may be shown again, and every page of the same host has the same renderer. It can
  be ended by the page's own WebView alone. So where that was closed before the host was forgotten
  nothing ends it, and `SECURITY.md` promises no more.
- **Whether the user sees the page or the app's own screen is one pure function,** `Sight.next`, and
  nothing else decides it. As long as the app is [locked](#the-app-lock) they see neither. A failed
  try changes neither: at a start the two change places twice at most, and once a link was up only
  the host's "not paired", versions that do not fit or the user's press take the page away. It lives
  on behind the app's own screen, unseen by TalkBack and without the keyboard. The one that the user
  opens there is the list of hosts. Whether it is open is one state for the whole app
  (`OwnScreen.kt`): Back, choosing a host and a finished pairing close it, and that another host is
  shown does not. `HostList` holds where in it the user is, and closes it on another host only once
  that one's page is there.
- **A page that waits while another host is shown has no link,** and nothing is asked of its host
  (`HostPage.kt`). It rests by `WebView.onPause`, and never by `pauseTimers`, which would stop the
  page that is shown too (`PageView.kt`). Its scripts then go on slowly, and after about a minute
  WebView stops the page altogether, until it is shown again. So nothing may wait for an answer from
  it.
- **A page takes no touch in its first half second in sight,** since it comes up right where the
  user has just pressed something else, nor in the half second after its top has moved in the
  window, as when a line above it comes or goes. A change of its height alone does nothing.
  `Touches.kt` alone sees to that. It goes by when the finger went down, not by when it is lifted,
  and ends one that is down as the page moves. It keeps Enter and Space of a connected keyboard from
  the page in the same way, by when they went down, but not as the page moves: what is being typed
  must lose no space. TalkBack's double tap is no touch and no key, and nothing here holds it back.
- **What the app has above a page is `AbovePage.kt`,** which alone says how high it is. It goes into
  `above` of `PageFrame` (`Frame.kt`), never beside it, so that the room for the system's bars and
  the keyboard is taken off once.
- **The strip above a page names the host of the very page that is drawn,** and never another one.
  The page is never asked for it.
- **What the user knows a host by is chosen in one way,** `KnownBy` in `pairing/`, after a pairing
  as on the host's own screen in the list. It also says when two hosts look alike.
- **A page is there to be seen from its first `layers` on, and by nothing else** (`PageLoads.kt`): what
  else it says it may say while it is still empty. One that never says it ends as `DrawsNothing`,
  where it can be tried again (`PageOnScreen.kt`).
- **The look that the app keeps is the user's, and the page's to read** (`KeptLook.kt`). The app knows
  nothing of its text but how long it is, gives it to the pages of the same host alone, and has none of
  it in a log. It lies in the host's folder and goes with that. Only `PageFiles` deletes such a folder,
  in one function, which calls `HostUi.letGo` before: a page that is still there would else write into
  the folder of the same host paired anew.
- **A kept look never keeps a page from starting,** since it would do so at each start again. The
  page goes on without one that it cannot read or draw (`takeKeptLook` in `ui/src/keptLook.ts`), and
  the app drops it where a page ends as `DrawsNothing` or `KeepsEnding`, before it opens the next
  (`PageOnScreen.kt`).
- **Unsent text is the user's, and the page's to read** (`KeptDrafts.kt`). A page that knows the
  offer `drafts` hands over each change, and the next page of the same host gets it back. The app
  compares the names of places, reads no text, and listens to the page that said hello last alone.
- **Once the app has missed a word of a page it keeps none of its text** (`PageCalls.hears`), and
  what it had goes: the word may have been that a text was sent. A line above the page says so, and
  the next page starts afresh.
- **Unsent text never keeps a page from starting** either, but it is not dropped for that. After a
  page that ended as `DrawsNothing` or `KeepsEnding` the next one is given none, and the one after
  that is given it again (`PageOnScreen.kt`). Meanwhile a line above the page says that there is
  text that is not shown.
- **No press goes out before the disk has what the page said before it** (`Presses.kt`). The page
  marks a text as being sent before it presses. So one that a later page finds without a mark was
  never sent, and may be sent. The press waits five seconds at most for a disk that neither writes
  nor fails: there alone a text without a mark may have been sent.
- **A text that stays after it was sent is worse than one that is lost** (`DraftsDisk.kt`): the user
  would send it again. So where the disk takes nothing, the file goes if something in it is gone by
  then, or if a press waits. Else the older file stays.
- **The disk is written every two seconds at most while somebody types,** and at once where it
  matters. `KeptDrafts` lists when. Whatever else can end the app, or take it from the front, calls
  `writesNow`. One write waits at most, whoever asks for it, and it takes what there is by then
  (`DraftsWrites.kt`).
- **What is around the page is decided in one place,** `colourAround` in `HostPageScreen.kt`: the
  colour behind the page and the system's bars, and whether the signs in those are dark or light. It
  is the page's own only while that page is seen (`Place.Seen` in `Place.kt`), and the app's own
  behind each screen of the app's.
- **Back never asks WebView's own history.** The page says how many layers it has open, and is told
  to close the top one (`HostPageScreen.kt`, and `takesBack` in `PageCalls.kt`). Only the page that
  is seen is told.
- **What the page does not hand over is lost with its WebView:** where the user was in it, photos
  that are not sent and, of a host whose Swarmed is older than that, what was typed. So there is a
  new one only when the last is of no use any more (`PageOnScreen.kt`), and the activity lives
  through every change of the phone's settings that the manifest names for it (`MainActivity.kt`),
  and through Back on an Android that would end it there (`Back.kt`). A page that waits keeps its
  WebView too. One waits at most, and `HostPages.openedAnew` says when a page the user had seen had
  to be opened anew, if text was lost with it.
- **A page never gets files of two versions** before it loads itself again (`PageLoads.kt`), and half
  a version never passes for a whole one: what says that it is whole is written last and deleted
  first (`HostUi.kt`, `VersionFolder.kt`).
- **No name of a file that a host gives becomes a path on the phone** (`VersionFolder.kt`), and no
  path says which host it is for (`HostId.hashed`), since paths stand in the texts of exceptions and
  in Android's own logs.
- **A press that is told wrongly is done twice.** So the page hears "not done" only where that is
  certain, and no answer where nobody knows (`Answers.kt`).
- **The oldest WebView is one number,** in `res/values/webview.xml`, and `phone/check-apk.sh` holds
  the real app to it: change both. It is the first that goes itself by the app's list of what the
  page may connect to (`Given.kt`), so it never goes below that. A test build has a lower one, in
  `src/debug/res`, so that an emulator will do. What the page is built for (`build.target` in
  `vite.config.ts`) is not tied to it.

## Between Rust and Kotlin

What crosses is in `crates/phone-ffi` on one side and in `:rust-api` on the other. The reasons are
in the comments there. The rules:

- **A failure is a value, not an exception,** with one case in Kotlin for each case in Rust.
  Neither side has a branch for "anything else", so a case added in Rust fails the build until
  Kotlin has it too, and a screen that forgets one does not compile. Only two things are thrown:
  Kotlin's own cancellation, and a bug in one of the three calls below.
- **A bug in Rust is a value too,** `Broke`, and the app lives on. It says where: by the file and
  the line, by the file alone for what goes on by itself (a kept link, and the wait for a pairing's
  yes), or by the call for a bug at the border. It never says what the panic said, which could hold
  an address. After it the app may keep or pair again. `Stopped` means only that the app itself
  ended it.
  - **Seven calls give nothing back,** and go on as if they had been done: `Phone.close`,
    `Kept.tryNow`, `Kept.rest`, `Kept.end`, `Pairing.tryNow`, `Pairing.end` and
    `RegisteringAtRest.end`. One that broke leaves one line in the app's log, with the place and
    nothing else.
  - **`Rust.pushed` leaves that line too, and gives something all the same:** a push that Rust broke
    on says that something waits, since the host had a reason to send it.
  - **Three calls have no case for it,** since nothing in them is known to panic: `Rust.phone`,
    `Phone.keep` and `PhoneKey.bytes`. Should one break all the same, it throws, and names the call
    and never what Rust said.
- **A call that Kotlin cancels ends in Rust too,** though the host may have done by then what was
  asked. Only a pairing, a kept link and the call of a link that rests (`RegisteringAtRest`) go on
  while nobody waits for them: until the app ends them, has the same `Phone` do something else, or
  holds them no longer.
- **Only the user and the phone's network are a reason for a try at once** (`Kept.tryNow`): the app
  is back before the user and not locked, they pressed Try again, or the network changed. The page
  never is by itself, and no request of its is one: it asks for the events again and again, and
  would keep the pauses from growing. The app tells of each reason as often as it likes, since Rust
  leaves alone what began a moment ago (`wanted.rs`). Such a try begins with a new endpoint, since
  an old one may wait half a minute before it dials its relay again. The old one is gone by then:
  two with one key take the relay from each other. So no other place makes room for a new one than
  `Caller::begins_anew`.
- **A link that rests wakes by `Kept.tryNow` alone,** and by no request. So the app has it rest only
  where that is sure to follow. Whatever waits for the link in Rust meanwhile counts its time with
  `Keeping::in_time`, which stands still as the link rests. One thing it does without waking, over a
  connection for that alone: it tells the host another push address (`Kept.pushRegisterAtRest`).
- **What a host sends has a limit before it is in memory.** In Rust all answers of a phone that are
  on their way share one room, and whatever reads one goes through `Body` (`answer.rs`). In the app
  each host's page has a `Room` of its own and only the `Memory` is shared, so that what one waits
  for never holds up another (`Room.kt`). What the app asks for by itself has a smaller limit, with
  `Request.atMost` (`Fetching.kt`).
- **What leaves Rust is counted before the next answer does.** Kotlin has a copy of its own, in the
  little memory that Android gives an app. So answers are copied one at a time (`copiesOneByOne`), and
  what counts them for the pages does it in there (`Room.Place`). Whatever else takes in large answers
  does the same, or has a small limit for each and for how many come at once.
- **The app keeps the relays it is given.** `Kept.relays` gives the same host with those it named, and
  the app keeps them at once in place of the ones it had. Rust goes by them already, but only for as
  long as this link is kept: the next `Phone.keep` knows what the app knows.
- **The key crosses as bytes only to be kept:** out once when it is new, for the app to keep it
  encrypted, and in once at each start. In between Kotlin holds an object, and nobody asks that for
  its bytes again: the copies made on the way are not wiped from memory.
- **Each kind of secret has a key of its own in the Keystore** (`AndroidKeySafe.Key`), which says
  whether another may take its place once it does not work. That of the hosts' keys is never
  replaced for that, since every pairing would be lost with it. Those of unsent text and of push
  addresses are, once in a start, and since Android 13 only where Android says that it is the key
  (`isOfTheKey`). The text that is loaded by then is written again with the new one, and for an
  address that cannot be read any more the phone gets another. Where Android's Keystore is not
  there, that says nothing about the key, whatever the version, and it does not end the app:
  whatever asks the Keystore does it in `fromKeystore`.
- **To look for a key and to make one is one step,** under a lock that is the key's own
  (`AndroidKeySafe.Key`). Two who both find none would else make one each, and what the first of them
  has encrypted could never be read again. It can take long, so nobody does it on the main thread.
- **A key that is not found may be there all the same** on Android 10 and 11, and to make one deletes
  it. So the one for the hosts' keys is made there only where no other host may have a key to lose
  (`Entries.othersMayHaveKey`), or by the user's yes to a question, which counts for that one press
  (`Pairer.tryAgain`). Everything else goes through `KeySafe.sealWithKept`, which looks for the key and
  encrypts in one call: a look before that says nothing of a moment later.
- **No key, code, address or word of the user's is in a log, a `toString` or an error.** So what
  holds one is no `data class`, whose `toString` shows all it has.
- **The library that ships names no folder of the computer that built it.** rustc writes the paths
  of the sources into it, and the home folder in them would say who built it: so the build has them
  cut short. A test build keeps them, for a debugger.
- **What UniFFI writes ends in `:rust`,** its exceptions too, since their texts show what they hold.
  Beside that module only the tests on a device see it, for the calls that Rust has for tests alone.
- **`loopback` never reaches an app.** With that feature of `crates/phone`, which is for tests, any
  certificate would do. It does not compile for Android or iOS.
- **`SwarmedApp` owns what Rust gives,** and nothing else does. Android makes this class once for
  each process, before any screen. So no part of the app names a process of its own in the manifest:
  two phones with the same key would cut each other off from the relay.
- **Android looks up names, and only the relays' are looked up.** `crates/phone` hands each lookup,
  a name and A or AAAA, to a trait, `Names`. `crates/phone-ffi` passes it on to `:rust`, which asks
  Android's `DnsResolver`. So Private DNS and a VPN are followed as the user set them, and the app
  never asks a public name server of its own choice. A lookup that fails has failed.
- **Every struct that crosses by value is first used alone, as the library loads.** JNA, which is what
  the code that UniFFI writes calls Rust through, describes such a struct at its first use, and two
  first uses at once can end the app (`crates/phone-ffi/src/lookup.rs`). Loading takes care of all
  but the answer to an async call that Kotlin implements, so the first of those crosses while loading
  too: `Engine.firstAnswer`. A new async method with another kind of answer needs a first one of its
  own, and `FirstUseTest` in `:rust` fails until it has one.
- **`:rust` stays as thin as can be,** since CodeQL
  [does not see it](lints-and-ci.md#ci).

## Words

Use these in code, pages and messages, and no others for the same thing.

- **Phone app**: Swarmed's own app for a phone. Not "mobile app": the docs use that for the apps
  agents build on a task's emulator. Its Kotlin part is not a "shell" either: here that word means
  terminals.
- **Page**: Swarmed's UI as a host serves it, wherever it is shown. In the phone app it is what
  fills the WebView, and the screens around it, such as those for pairing, are the app's own.
- **Phone screens**: Swarmed's screens for a phone, part of its UI, in a paired browser as in the
  phone app. The desktop's in a narrow browser is the **full window**, which the phone app never
  shows.
- **Bridge**: the messages between the page and the app around it. What is between the app and the
  host is no bridge but the link.
- **Test build**: the phone app as agents, CI and anyone else build it. It has an ID of its own,
  `dev.kauneckas.swarmed.dev`, and is signed with the debug key of the computer that built it. So it
  installs beside the real app and can never replace it.
- **Unsent text**: what the user typed on a page and did not send: a message, New's words, comments
  on lines. In the code of the app and of the bridge it is a **draft**, which has nothing to do with
  a pull request's. The **place** is where on the page it stands, by a name that the page gives it.
- **Share**: what another app handed over by Android's share menu: a text, images or both. It
  **waits** until it is **placed**, which is to put it into a message, or **dropped**. The one that
  waits is the **first**, and one that came after it the **newcomer**. In pages for users it is
  "what was shared from another app". Not "attachment", which is a file that a message names.
- **Host**: the Swarmed a phone reaches. The desktop app and `swarmed serve` on one data directory
  are one host, since they share the host key. Pages for users say "this Mac".
- **Remote access**: letting devices in from elsewhere, and the setting for it (`remote_access`).
  [Browsers](../configuration.md#remote-access) need no other; the phone app
  [has one more](../configuration.md#turning-it-on), `remote_phone`, which counts only with it.
- **Stand-in host**: a program for trials that pairs and keeps a link as a host does, and has
  nothing of a Swarmed. It can hand out a build of the UI with made-up answers.
- **Paired device**: a browser or a phone app the user let in. One list holds both, and Settings
  shows the phones apart. A browser is known by its token, a phone app by its key.
- **Not paired**: what a phone hears that the user revoked, or that has just taken itself off the
  list, and no other. It hears so as it calls or, if the user revoked it, by the last push too. The
  app then deletes what it holds of that host, but for what the user knows it by, so a host says it
  only when it is sure. Otherwise it says "try again", and the phone keeps everything.
- **Revoke** and **unpair**: the two ways to end a pairing. The user revokes a phone on the host,
  which keeps its key to tell it "not paired", and for a while what the last push takes. They unpair
  on the phone, which takes itself off the host's list, and the host keeps nothing of it.
- **Pairing code**: the one-time code a host shows, as a QR code and as text, for a phone app to
  pair by. A browser's is another: eight letters, or an address with them in it.
- **The code's key**: the key a phone calls with to use the code up, whose seed is in the code. It
  lets nobody in. From then on the phone calls with its own key.
- **The number**: four digits that the phone and the host both show, for the user to compare. It is
  no code: nobody types it.
- **The yes**: the user's answer, on the host, that the two numbers are the same. Nothing else pairs
  a phone app.
- **Rest**: what a link does while the app is not before its user, or is locked. It has ended with a
  goodbye, or never began, and nothing is tried until the app wants it again. All that it may do
  meanwhile is to tell the host another push address.
- **App lock**: the phone app's own, which has Android ask who holds the phone before the app opens.
  With it the app is **open** or **locked**. The code calls a locked app `closed`. These pages do
  not: "a phone whose app is closed" is one whose app is not running, or not before its user.
- **Screen lock**: the phone's own, a PIN, a pattern or a password, with a finger or a face beside
  it. A **locked phone** is one that asks for it, as in "notices on a locked phone", and says
  nothing of the app lock. What answers either lock is a **proof**.
- **Stranger**: whoever calls a host that knows them neither as paired nor as revoked, nor by a
  pairing. They are refused before there is a connection. A refusal says nothing of a pairing, so a
  phone that gets one keeps everything too.
- **Relay**: a server on the internet that passes on what it cannot read. Every connection from a
  phone begins at one, and goes on directly where the network allows it.
- **Word**: what a host says by itself to a phone that is connected, on the stream of the first
  messages. There is one so far: the relays the host is found at from now on. A phone skips a word it
  does not know.
- **Going**: how a host ends its connections as it quits, and also when the phone app is turned off
  or the host key becomes another one. The phone then tries again at once, since another Swarmed on
  the same data may take over.
- **Host key**: the secret key [phones know a host by](../configuration.md#the-host-key), in
  `phone-host.key` in the data directory.
- **Host ID**: the public half of the host key, by which a phone finds the host. It lets nobody in
  and is [kept private all the same](../../SECURITY.md#the-phone-app-not-released).
- **Request**: one thing a phone asks of the host, on a stream of its own, and the answer to it.
- **Door**: the part of the host that a request is for: the page's files, agents' documents, what
  Swarmed does and tells, the way off the list of paired devices, or a phone's pushes. Each has code
  of its own.
- **Push**: an encrypted message by which a host tells a phone that is not connected what waits,
  sent through Google's push service. What the phone shows of it is a **notice**, and pages for
  users say only that: "notices on a locked phone". A **sample** is a push that says nothing of what
  waits, sent as the user asks for it in the app. The **last push** says "not paired" to a phone
  that the user revoked, and shows nothing: pages for users call it "a last message". What a push
  holds, and the rules for changing that, are in
  [`crates/protocol/recorded/README.md`](../../crates/protocol/recorded/README.md#pushes).
- **Push address**: where a phone gets its pushes, a web address at Google's push service that its
  app registers with the host. It is a secret, and says nothing of the network the phone is in.
- **Signing key**: the key a host signs its pushes with, in `phone-push.key` in the data directory.
  It is not the host key. A push address is good for one signing key alone.
- **Signer**: the public half of the signing key that a push address was asked for with. Once the
  host signs with another key, that address is over.
- **Instance**: one registration of the phone with Google's push service, for one host, by a name
  made up at random. One that is over never comes back: the next has another name. With its address
  and what the host knows of that it is a `Place` in the code of `notices/`, which is not the place
  of an unsent text.
- **Push library**: UnifiedPush's, which gets the phone its addresses. There are two: the app's code
  asks `connector`, and that has `embedded-fcm-distributor` ask Google.
- **Kind**: why a session waits: it needs the user, failed or has finished. The user turns each off
  in Android's settings, for all hosts at once. Android's code calls it a channel.
- **Press**: what the user pressed on a device elsewhere, with a name by which it is done only once
  and can be asked after. A paired browser may name its own the same way.
- **Run**: one Swarmed from its start until it quits. It remembers presses for that long, so a press
  names the run it is meant for.
- **Protocol number**: which version of their common language a host and the app speak. They agree
  on one as they connect. It is not Swarmed's own version.
- **Too old** and **behind**: a host and an app that have no protocol number in common cannot
  connect, and the one with the lower numbers is too old. Where they have one in common but the
  newest of each differs, they still work, and the one whose newest is lower is one break behind: it
  has to be updated in time.
- **Break**: a change that moves the protocol number. What counts as one is in [the rules](#rules).
