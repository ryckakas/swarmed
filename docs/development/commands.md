# Building, running and checking

[← Back to README](../../README.md)

Every command of the repository is written down here and nowhere else.

## Building from source

Needs Rust, which rustup installs at the version `rust-toolchain.toml` pins, and Node with
Corepack, which brings pnpm. On Linux it also needs Zig 0.17 on the `PATH`: the core keeps
terminals' screens in libghostty-vt, Ghostty's terminal library, and Ghostty publishes no prebuilt
one for Linux, so there it is built from its source. Either way the first build downloads it; to
build offline, set `GHOSTTY_RELEASE_DIR` to a directory holding the release's files.

```sh
corepack enable && pnpm install # once
pnpm build                      # type check, then the UI into ui/dist
cargo run -p swarmed -- --help  # the command
pnpm app:build                  # Swarmed.app, in target/release/bundle/macos
pnpm app:install                # the same, copied into /Applications
pnpm app:dmg                    # a disk image of it, for handing on
```

What a release ships is built by `scripts/build-release.sh`: see
[RELEASING.md](../../RELEASING.md).

**`ui/dist` comes first.** The app crate and the command embed it when they compile (the command
through `crates/cli/build.rs`, for `swarmed serve`), so before `cargo clippy` or `cargo test` on
the whole workspace run `pnpm build` once, or stand in for it:

```sh
mkdir -p ui/dist && touch ui/dist/index.html
```

A command built with that empty page counts as built without the window's files: its `swarmed
serve` refuses to start. So does one built from a repository whose path is not UTF-8, which the
build warns of:
`The window's files are not built into swarmed, so swarmed serve serves nothing: <path> is not UTF-8.`

### The phone app

The Android app in `phone/android/` has a part in Rust, which its build compiles too. It needs:

- **JDK 21.**
- **The Android SDK**, with platform 37.2, build-tools 36.0.0 and the NDK 30.0.16248370, which links
  the Rust part. The SDK is found where Android Studio puts it; for one in another place, set
  `ANDROID_HOME`, or name it in `phone/android/local.properties` as Android Studio does.
- **Rust from rustup**, as for the rest, with the targets of the two kinds of processor the app runs
  on: a phone's, and that of an emulator on a PC.

It needs no `pnpm install`.

A build never downloads a missing part of the SDK: it fails and names it. So install all of it once
(`sdkmanager` is in the SDK's `cmdline-tools/latest/bin`). The NDK is a download of 1 GB and takes
3 GB on the disk.

```sh
sdkmanager "platforms;android-37.2" "build-tools;36.0.0" "ndk;30.0.16248370"
rustup target add aarch64-linux-android x86_64-linux-android    # inside the repository
```

**A new version of Rust needs its targets again**, since each version has its own. After
`rust-toolchain.toml` moved, run the second line once more. Until then the build fails, and says
that the target may not be installed.

**Where the build looks for cargo:** on the `PATH`, then in `$CARGO_HOME/bin` and `~/.cargo/bin`,
then where Homebrew puts rustup. So it finds one from Android Studio as well, which knows nothing of
a shell's `PATH`. For a cargo in another place, name its folder in `phone/android/local.properties`,
and only that one is taken:

```properties
cargo.dir=/path/to/the/folder
```

The commands:

```sh
pnpm phone:build                # a test build, as an APK
pnpm phone:check                # everything that is checked: see Checks
pnpm phone:format               # formats the Kotlin code and the build scripts
pnpm phone:checksums            # after a dependency changed: its checksums, written anew
pnpm phone:device-test '<serial>'   # the tests that need a device, on this one: see below
pnpm phone:install              # the real app, signed, onto a phone: only the maintainer runs it
```

All six go through `phone/gradle.sh`, which also runs any other Gradle task:
`phone/gradle.sh <arguments>`. What a test build is, is in [The phone app](phone.md#words), and
when to renew the checksums in [Lints, dependencies and CI](lints-and-ci.md#gradle).

A test build has the Rust part as cargo's `dev` profile builds it. With
`pnpm phone:build -PrustProfile=release` it has it as the real app does.

To put the test build on a phone or an emulator, take its serial from the list and name it, since
more than one can be connected (`adb` is in the SDK's `platform-tools`):

```sh
adb devices
adb -s <serial> install -r phone/android/app/build/outputs/apk/debug/app-debug.apk
```

`-r` installs over the build that is there and keeps its data.

**A test build shows a host's page in an older WebView than the real app does:** from version 119 on,
so that an emulator will do, where the real app needs 152. From 152 on WebView is to go by the app's
list of what the page may connect to, which nobody has tried on that version yet. An older one does
so only with two features turned on by hand, as `phone/device-test.sh` does for its run, and only on a
test image of Android. So whoever uses a test build on a phone needs WebView 152 or newer there for
the same protection. In an older one the page says in the place of each view that it cannot be kept
off the network, and waits for **Show**.

**A picture from the emulator can lack parts of a row**, as seen with WebView 149 there: its software
graphics lose them with multisampling, and the page is not at fault. To tell, put
`_ --gpu-rasterization-msaa-sample-count=0` into `/data/local/tmp/webview-command-line` on a test
image, start the app anew, look whether they are back, and then delete the file.

**To see what is on the emulator's screen for a moment only,** record it from outside Android, which
also shows the windows that the app made secure, such as its lock's. Android's own `screenrecord`
has those black:

```sh
adb -s <serial> emu screenrecord start --time-limit 60 --fps 60 /absolute/path/to/a.webm
adb -s <serial> emu screenrecord stop
```

It has 20 to 40 pictures a second, at uneven times. What such a recording proves is in [The app
lock](phone.md#the-app-lock).

**The tests that need a real Android** are in `phone/android/app/src/androidTest`. They are few, and
none needs a host:

- the Rust part loads, and the screen shows its version;
- a panic in it breaks one call and not the app, and a cancelled call ends in it;
- a link to a host that is not there is tried again until it is ended;
- Android lets the app look up a name, and says when there is none;
- the phone's key for a host is in none of the app's files but encrypted, opens again after a new
  start, and opens for no other host; and the Keystore gives nobody the key it is encrypted with.
  Where that one is not found, none is made if it may be there all the same, as on Android 10 and 11;
- text that was typed and not sent is in none of the app's files but encrypted, and not in the log.
  It is back after a new start, and its file goes once it is sent or cleared or its host is
  forgotten. Without its key it is lost, and the key for the host still opens. A key for it that
  does not work is replaced, once in a start, and the file of another host is known to need another
  write then;
- the app's lock with a PIN: without a recent unlock of the phone the app stays locked, and shows
  and loads nothing of a host, until the PIN is typed into Android's dialog. The phone's own unlock
  opens the app with no dialog;
- a push that is encrypted as a host does it opens with the phone's own key, and only whole. The
  broadcast of one reaches the app, which gives up an instance that no host has. The app writes
  where a host's pushes go only encrypted, and reads it again after a new start;
- what a push says is shown as a notice, whose side for a locked phone names nothing, and it goes
  with the next push that does not have it. Pressed, it opens the app and tells it which session.
  Android lists the three kinds of notices, each with the weight that the app gives it. No test on a
  device goes the whole way from the broadcast to the notice but `NoticesToLookAtTest`, which does
  so only if a run asks for it, as told below. `PushReceiverTest` does, without a device;
- the page in the app's WebView, with a small test page in the tests' `assets` in place of a host's:
  none of the ways that it tries to another address leads out of the app, only the page itself is
  heard, links lead out only after a touch, Back closes its layers, it is there again after its
  renderer ended, and nothing that it showed is on the disk or in the log;
- views and MCP apps in frames of that page, also made up for the tests: five come by themselves,
  one of another host does not, and none finds the app, a file, the page's storage or another view.
  No way that they try leads out, also where their documents come without the headers that hold
  them. The check that the page runs says whether this WebView goes by their list;
- an MCP app reaches the server that it declared, and the page, a view and an app that declared
  another do not. The way is shut while another host is shown, and what is open ends with the app's
  frame. The server is told neither the app's name nor the phone's model;
- a page that hangs because of a view in it is there again without that view, and with what was
  typed;
- a photo from the camera or the gallery reaches the page byte for byte, neither opens without a
  touch, and no picture is left once the page has closed or loaded itself again. Android's own
  screens do not open for this: the test stands in for them, with pictures that it draws. Those for
  the gallery it puts among the device's photos, and takes them out again. Only two tests open
  Android's picker. Behind it the page loads itself again in one, and loses a view in the other, and
  can have photos chosen after that;
- the page's own field opens for photos while a view asks for them all the time, and the view gets
  none. WebView can drop the page's field meanwhile, which takes another press of the plus. The test
  presses again for that alone, four times at most, and prints how many it took;
- what another app shares comes whole out of that app, which is the tests' own, with a process and a
  user ID of its own: an image is drawn upright and says nothing any more of where it was taken, one
  that stopped in the middle is told as unread, and one that never ends is given up. Any number that
  never write anything keep no thread from the next one, and an app that ends as it is asked leaves
  this one and the rest of the share as they are. A file of the phone app's own is refused, though
  the other app hands it over. By Android's own way a share opens the app and waits, and none of its
  files can be read. Dropped, none is left;
- a shared image reaches the page once, and no view and no MCP app, also with the page's own word
  for it;
- a page does not get what it has no use for, and from an empty frame, where it still finds the
  functions that open files, it opens none;
- what a page keeps on the phone is there for its own host's next page and for no other host's, and
  it can keep no cookie and no service worker. What the page of a forgotten host kept is gone at the
  app's next start. What is in a folder that WebView has forgotten is found by no page and deleted,
  and the app can read the list that this WebView keeps of its folders.

What a page may do depends on the device's WebView, so the tests of the page print its version.
Each way out is first tried in a WebView without the app's rules, where it has to reach the test's
own listener on the device: a test that sends nothing at all would pass otherwise.

WebView deletes what a forgotten host's page kept only in a process that has not used it. So the
command runs `KeptApartTest` a second time, in a new process, which fails if it finds nothing to
delete. In the first run that test prints that this is not checked there, as it should.

**The app's lock is off for all of these tests but its own.** On a phone with a screen lock they
would else wait at Android's dialog for ever. `LockIsOff` has the app read that it is off before the
first test of each run, and puts back at once what the test build had in its own data.

**No test on a device asks Google for an address,** whatever it does with the app. `AsksNobody`
puts another push library in the place of the real one before the app starts, for every test: the
tests' manifest names it to the runner, beside `LockIsOff`.

**The tests of the lock set a PIN,** 1234, and take it away again. So they run only on an emulator
that has no screen lock, and print elsewhere that this is not checked there. The command runs each
of them in a new process, since an app that was open stays so for five minutes, whatever the key
says.

**After a run that breaks off,** as by Ctrl-C, the command itself takes away the PIN and the host
that the tests of the lock made up. Only if the command was killed do the two stay. Then take the PIN
away, and remove the test build as told below:

```sh
adb -s <serial> shell locksettings clear --old 1234
```

**To have a notice stay for somebody who looks,** on the locked phone or to press it, run
`NoticesToLookAtTest` by itself and name a recorded push (`-e stays <push>`). The whole command is
in the comment of the class. Without a name it does nothing, so in the run of all tests it only
prints that. With one, the test build is paired with a made-up host afterwards, so remove that
build, as told below, before the other tests run.

**To share something into Swarmed's own UI,** from any app on the phone, run `ShareToTryTest` by
itself. It shows the UI as `pnpm build` made it, over a host in the test that answers with what is
in `assets/host/answers.json` and does nothing. For as many minutes as you say it prints each
command that this host is asked for. The commands are in the comment of the class. It needs no
network. It runs with a runner of its own, and in the run of all tests it only prints that it did
nothing. With it too, the test build is paired with a made-up host afterwards.

**The permission to show notices stays with the test build.** From Android 13 on
`NoticesOnAndroidTest` gives it to that, and to take it back would end the app, and the tests with
it. So to see Android's question at the switch for a host's notices, remove the test build first, as
told below.

On a test image (a `userdebug` build of Android, as Google's emulator images without the Play Store
are) the command sets flags for the WebView, and takes them away at the end:

- **Two features,** with which an older one goes by the app's lists too. Where the WebView does not
  know the lists all the same, the tests say so in what is printed.
- **Where names lead.** Any below `reach.example`, which nobody can have, is the device itself, and
  no other is found. So the tests have a server there for their MCP apps, with a certificate that
  they make as they run and that they alone accept. No name server is asked for anything.

One of those names, `kept.reach.example`, is also reached by `http:`, in a test build alone
(`src/debug/res/xml/network_security.xml`). WebView's cache keeps nothing that came with such a
certificate, so what empties it is tried with that.

A phone that is no test image reads no flags. The tests that need such a server then print that
nothing was looked at, and all others run there too. That is where to try a view's ways out on the
WebView that the real app needs, and it needs no pairing.

The command builds the test build and its tests, installs both on the device that you name, an
emulator or a phone, and runs them there:

```sh
pnpm phone:device-test '<serial>'
```

It passes only if at least one test ran and all of them passed; one that was left out counts as
failed. Never use Gradle's own `connectedAndroidTest`: it installs on every device that is
connected.

**Seven of the tests need a network,** so on a device without one the command always fails: one in
`RustBorderTest`, two in `LeftOutTest` and four in `WaysOutOfViewsTest`. If it is these seven and no
other, nothing is wrong. The command stops after them, so run by hand what follows in
`phone/device-test.sh`: `KeptApartTest` a second time, and each of the two tests of the lock in a new
process.

**The test build on that device must not be paired.** The command installs over the one that is
there, which keeps its pairings, and a paired app shows its host's page.
`RustOnAndroidTest#the_screen_shows_the_version_that_rust_says` then fails with "A WebView method
was called on thread Instr". So remove the test build first, which deletes its pairings too:

```sh
adb -s <serial> uninstall dev.kauneckas.swarmed.dev
```

`pnpm phone:device-test` takes no flags for Gradle. To test the Rust part as the real app has it,
run its two steps by hand, as CI does. The second builds nothing and takes the APKs that are there:

```sh
phone/gradle.sh -PrustProfile=release :app:assembleDebug :app:assembleDebugAndroidTest
phone/device-test.sh '<serial>'
```

**What is in an APK** is checked by a script, since a build passes with a wrong native library:

```sh
phone/check-apk.sh phone/android/app/build/outputs/apk/debug/app-debug.apk
```

It fails, and names the library, if the APK is not for exactly the two kinds of processor, if the
Rust part is missing for one of them, or if a library does not load where memory is in pages of
16 KB, as on newer phones. It also holds the real app to the oldest WebView that shows a host's
page: that number stands in `app/src/main/res/values/webview.xml` and in the script, and changes in
both. A test build may have a lower one. CI runs it on the APKs it builds, and `pnpm phone:install`
before it signs one.

**The real app** is built, checked as above, signed with the maintainer's key and installed by one
command, over the one that is there, which keeps its pairings. It runs on a Mac, and says what is
missing before it builds. [RELEASING.md](../../RELEASING.md#the-phone-apps-signing-key) says how the
key is made and kept, and what to answer when macOS asks for its password.

```sh
pnpm phone:install              # on the phone, if it is the only device connected
pnpm phone:install '<serial>'   # on this device of those that `adb devices` lists
```

- **An agent never runs it.** The one exception is to try a change to the script itself: with a key
  made for the trial, on the task's emulator, named by its serial. `SWARMED_PHONE_KEY` names that
  key's file, and `SWARMED_PHONE_KEYCHAIN` the file of a keychain made for the trial that holds its
  password under the same name. The command says when one of them is set, before it builds and again
  when it signs, so that nobody signs with another key unawares.
- **By cable** the phone needs USB debugging. Tap Build number, under About phone in its settings,
  seven times: that brings up Developer options, where USB debugging is. Then connect the phone and
  allow this Mac when the phone asks.
- **By Wi-Fi**, from Android 11 on, turn on Wireless debugging in Developer options, with the phone
  and the Mac on the same network. "Pair device with pairing code" there shows an address and a code
  for `adb pair <address>:<port>`, needed once. Then `adb connect <address>:<port>`, with the
  address and port that the Wireless debugging page itself shows, unless `adb devices` lists the
  phone already.
- **The phone may block it.** Some makers' phones have a protection of their own against installing
  over USB. Turn it off in the phone's settings for the install, and on again afterwards.

## Running it while you work

```sh
pnpm dev                        # the UI alone in a browser, on sample data
pnpm app                        # the desktop app (tauri dev)
```

`SWARMED_FAKE_AGENT=1` has every session run a scripted agent instead of a real one. How to check a
change to the UI with `pnpm dev` is in [The UI](ui.md#checking-a-change).

A development build [keeps no agents up to date](../coding-agents.md#kept-up-to-date) by itself. **A
release build on a data directory of its own** (`SWARMED_DATA_DIR`) does update this machine's agents,
and knows nothing of the sessions your installed Swarmed runs on them: set `agent_updates = false` in
its `settings.toml`, or run it with `SWARMED_FAKE_AGENT=1`.

## Checks

CI runs these (`.github/workflows/ci.yml`), and a branch passes them locally before it is pushed:

```sh
cargo fmt --all -- --check      # formatting: rustfmt.toml
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace --all-features
cargo deny check                # advisories, licenses, duplicates: deny.toml
cargo shear                     # dependencies nothing uses
scripts/check-tauri-versions.sh # a Tauri crate and its npm package: same major and minor
scripts/check-tauri-versions.test.sh    # that this check finds a pair that differs
typos                           # spelling: _typos.toml
taplo fmt --check               # TOML formatting: .taplo.toml
zizmor .github                  # workflow security
actionlint                      # workflows, and shellcheck on their run: blocks
shellcheck install.sh scripts/*.sh phone/*.sh
gitleaks git --redact           # secrets, in the whole history: .gitleaksignore

pnpm lint                       # Biome, format and lint: biome.json
pnpm typecheck                  # tsc, strict: tsconfig.json
pnpm complexity                 # bonsai-lint over ui/src
pnpm test                       # Vitest
pnpm build

pnpm phone:check                # the phone app: ktlint, detekt, Android lint, warnings, JUnit
pnpm phone:build
phone/gradle.sh :app:assembleRelease    # unsigned: only that this variant builds too
phone/check-apk.sh <apk>        # on the APK of each of these two builds
pnpm phone:device-test '<serial>'
```

- **Clippy and the tests run on macOS and on Linux**, so code must compile on both.
- **The phone app's five** are for a branch that its job in CI runs for:
  [which one that is](lints-and-ci.md#ci). How the last two are run is under
  [The phone app](#the-phone-app).
- **An advisory fails no run.** One is published against crates already locked, so `cargo deny
  check` can report one your change did not bring.
- **A made-up secret in a test** is marked `gitleaks:allow` on its line; one already in the history
  is listed by its fingerprint in `.gitleaksignore`.
- **CodeQL** (`codeql.yml`) also scans `main` in every language the repository has, and a pull
  request in the languages whose files it changes. It reads Kotlin only while the phone app is
  compiled, so that scan compiles the app's Kotlin, without Rust; no other language needs a build.

What the lints ask of the code, and how CI is kept, is in
[Lints, dependencies and CI](lints-and-ci.md).

## Tests

The core's integration tests are one binary (`crates/core/tests/integration/main.rs` says why): a
new file goes in there as a module, never beside it. One file's tests run with:

```sh
cargo test -p swarmed-core --test integration <file>::
```

The tests of `crates/phone` need its feature `loopback`, which has it use a relay on this computer.
Without it `cargo test -p swarmed-phone` leaves out all that need a link, and passes. The commands
under [Checks](#checks) turn it on. By themselves they run with:

```sh
cargo test -p swarmed-phone --features loopback
```

### Trying a pairing

Two programs do one side each of a pairing, over the relays the phone app really uses.

**The phone's side,** against your own Swarmed. It asks for the text under the QR code that `swarmed
device pair --app` shows:

```sh
cargo run -p swarmed-phone --example pair
```

This program and `swarmed device pair --app` are for a person: an agent runs neither against the
user's Swarmed. Leave out `--all-features`: with `loopback` on, the program takes a code's relays
only if they are on this computer. It is called "Test program for pairing" in the question and in
the list of devices. Its key is written nowhere, so all that is left to do afterwards is to revoke
it, with `swarmed device revoke ID`.

**The host's side,** for the app on an emulator or a phone, and for agents too. This stand-in host
has nothing of a Swarmed: it reads no data directory, offers nothing of this computer but the files
of the folders it is started with, and its key is gone once it ends.

```sh
cargo run -p swarmed-phone --example host
```

Started like this it has nothing to show. With two folders it hands out a page as a real host does,
the UI that `pnpm build` left in `ui/dist` over made-up answers:

```sh
cargo run -p swarmed-phone --example host -- \
    --ui ui/dist --calls crates/phone/examples/host/made-up
```

`--name NAME` says what the app calls it, to tell several of them apart that run at the same time.

It prints a code as text, to paste into the app, and takes these words, each with Enter:

| Word | Does |
| --- | --- |
| `yes`, `no` | answers for the phone that asks, after you compared the number |
| `unpair` | tells every paired phone that it is not paired any more |
| `code` | shows another code, in place of the one before |
| `older`, `newer` | is a host too old, or too new, for the app from then on |
| `ahead` | is a host one break ahead of the app from then on, which still works with it |
| `refuse` | refuses every call from then on, as a real host does that of a phone it never knew |
| `later` | tells every phone from then on to try again later |
| `keep` | is a host from then on that is too old to let a phone take itself off the list, and to know of notices |
| `usual` | ends each of these six, `huge`, `slow` and `nolist` |
| `off`, `on` | switches notices on a locked phone off, or on again as they are at first |
| `rekey` | has another key for notices from then on, so that every phone needs another address |
| `gone` | has the address dead of every phone that is registered for notices, as if Google did not know it any more |
| `nosample` | has the next sample of a notice not get to Google |
| `ask` | has a made-up session ask for permission |
| `drop` | ends every link, so that the phones come again |
| `early` | does the same as a phone next asks for the overview, which is among the first it reads |
| `large` | gives the first conversation a past of several megabytes, and ends every link, so that it is read anew |
| `many` | has a thousand texts come to the first conversation at once |
| `update` | goes over to the UI of `--next-ui`, as when a host is updated, and back the next time |
| `huge` | answers every call from then on with just under 64 MB, and sends the first script of the UI as large |
| `slow` | does at once what is pressed from then on, and answers it 20 seconds later, so that the app can be ended in between. What came of a press it says after 6 seconds |
| `nolist` | gives out views and MCP apps from then on without the list of what they may connect to, as a Swarmed did before it sent phones one |

It says of each phone whether it is connected directly or through a relay, when it is gone, and when
it has taken itself off the list. It also says which commands were pressed in the app, which came
again and were not done twice, and how many pictures a message had, with the bytes of each. It keeps
none of them and shows none.
Ctrl-Z pauses it, so that the app loses its host, and `fg` brings it back with the same key. Ctrl-C
ends it for good: what was paired with it stays without a host.

`older` to `usual`, `huge`, `slow` and `nolist` end every link too, so that the phones come again and
find it so. After `older` and `newer` the app tries again only as its user presses **Try again** or
comes back to it.

**No notice ever comes from it.** It takes a phone's registration and answers as a real host does,
also a sample, but nothing goes to Google: a phone that hears "sent" gets none. It shows nothing of
what a phone registered with. It only says that the phone did, which kinds its user turned off, and
whether the address was dead before or is another one than the phone gave last. Its key for notices
is made up anew in each run. After `unpair` it sends no last push either: a phone that is away hears
of it only as it calls.

`off` to `nosample` end no link, as nothing of the kind does at a real host. A phone that is connected
hears of it only as it asks: for a sample, as it registers, or how notices stand. To have it ask that
anew, end its link with `usual`, or with `drop` where there is a page. After `gone`, whichever comes
first says so: a sample, or how notices stand.

The last nine need a page. What to know of that:

- **The folders are read once, as it starts, into memory.** A link in one of them is refused, and no
  request leads to the disk. Give it only what any phone paired with it may see.
- **The made-up answers are one JSON file for each command,** `overview.json` for `overview`, of the
  shapes in `ui/src/api/types.ts`. `made_up.rs` beside their folder says how an answer depends on an
  argument, and how times are written. A command without a file is refused as an unknown one.
- **Some things happen,** in memory alone: a permission request goes once it is answered, a message
  that is sent is in the conversation, a task that is started is there with its words, and the
  session at work goes on writing by itself.
- **The chat "Draw the tides" has two views and two MCP apps.** One of the views has links. The first
  MCP app declares nothing, so it shows by itself. The second declares `https://tides.example` and
  waits for **Show**. Each has a button that loads from there and one that loads from
  `https://elsewhere.example`, which neither declares. No server has either name, so all that they
  can say is whether the policy let the load through. **Refresh** calls a tool that waits for a
  permission.
- **With `nolist` all four show as before,** but the second MCP app gets nothing from what it
  declared: where the list is missing, the phone app lets nothing through.
- **`--next-ui` names a second build,** which needs another fingerprint than the first.
- **An app asks for the files of a UI only if it does not have that one yet.** So for the huge
  script type `huge`, and then `update`.

**The code gets onto an emulator** without anybody's hand in two ways:

- **As text.** Type it into a text field there, such as the search in Android's settings, with `adb
  shell input text`, some 80 letters at a time. `adb shell input keycombination 113 29` selects it
  all and `113 31` copies it. Then press **Paste a code** in the app.
- **As a picture before the camera.** `adb emu virtualscene-image wall FILE` hangs a picture up in
  the emulator's room, and `adb emu automation play` with `Walk_to_image_room`, from
  `emulator/resources/macros` in the Android SDK, leads the camera to it. The first scan after a
  change may still see the picture from before. Delete the file afterwards.
