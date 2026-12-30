# Lints, dependencies and CI

[← Back to README](../../README.md)

The commands themselves are in [Building, running and checking](commands.md).

## Lints

The policy is in `Cargo.toml` (`[workspace.lints]`), `clippy.toml`, `biome.json` and
`tsconfig.json`, with the thresholds. What those files do not say:

- **Complexity is denied, not warned of**, in Rust (`excessive_nesting`, `too_many_lines`,
  `cognitive_complexity`) and at the same bar in TypeScript (Biome and bonsai-lint): restructure
  the code instead of loosening a limit.
- **An `#[allow]` needs a `reason = "…"`.**
- **Public items are documented**, the first paragraph one short sentence. Private items get a
  comment only for the "why".
- **No `unwrap()`**; tests use `expect("…")`.
- **No `println!`**, which panics on a closed pipe: the CLI writes through its `say` helper.
- **`unsafe` is forbidden in every crate but `crates/webkit`**, and there it is for one thing: turning
  two features of WebKit's off for agents' views, which takes calls that no binding has. Nothing else
  goes into that crate, and no other crate gets an exception. `forbid` takes none, so the crate has
  the workspace's list written out with `deny` in that one line, and a test holds the two together:
  a lint changed in `Cargo.toml` is changed there too. Each place says why it is one, in an
  `#[expect(unsafe_code, reason = "…")]` of its own, and why it holds, in a `// SAFETY:` comment.

### Kotlin

The phone app is held to the same bar. Its policy is in `phone/android/`: `.editorconfig` for
ktlint, which formats, `config/detekt.yml` for detekt, which holds the complexity, and the root
`build.gradle.kts` for Android's lint and the compiler. What they do not say:

- **The root build holds every module to it**: an app, an Android library, a plain Kotlin module. So
  a module's own script says nothing about it. A kind of module it does not know yet fails the
  build.
- **One module is held to nothing:** `:rust-generated`, the Kotlin code that UniFFI writes at each
  build, where nobody could mend a finding. So that none of ours hides there, the build fails if the
  module has a `src` folder.
- **Every finding fails the build**, a warning of the compiler or of Android's lint too. As above:
  restructure the code instead of loosening a limit.
- **A rule that is off says why**, beside the line that turns it off.
- **Tests run without a device**, those of the app's screens included (Robolectric), and Rust is
  called on the computer that builds. Only what needs a real Android is tested on one, in
  `app/src/androidTest`: [how to run it](commands.md#the-phone-app).

## Dependencies

- They are declared once in `[workspace.dependencies]` and inherited by the crates.
- **A second version of a crate has to be chosen.** Tauri's dependency tree and cpal's Android
  backend are exempt as a whole: one `#![allow]` each in the app crate, in `crates/webkit` and in
  `crates/dictation`, and Tauri's in `deny.toml` too. Beyond them a duplicate is allowed only by
  name, with where it comes from: in `clippy.toml`'s `allowed-duplicate-crates`, and in
  `deny.toml`'s `skip` where `cargo deny` finds it too.
- **`cargo deny` checks only the platforms Swarmed is built for:** macOS, Linux, and Android for the
  phone app's crate. What a dependency brings for any other is in `Cargo.lock` and never built.
- **Some crates and calls are refused for what they do**, with the reason beside each. `deny.toml`
  bans `portmapper`, the crates that would print what iroh logs (`tracing-subscriber`, but for
  iroh's own relay in the tests, and the usual loggers), and `reqwest`'s `http3`. `clippy.toml`
  refuses opening an iroh endpoint outside the one function each crate has for it, early data, and
  `ClientBuilder::build`, `Client::new` and `get` of `reqwest` anywhere but [where pushes are
  sent](core.md#where-things-go). It cannot refuse `Client::default()`, which is a trait's, so see to
  that one yourself. One that fails there means another way to do it, not an exception.
  Only tests have some, to be a caller that does what Swarmed never does.
- **No build has a log call of iroh's in it.** A feature of `log` and `tracing` leaves them out, and
  the ban on loggers is a second guard. Each crate that opens an iroh endpoint names both crates
  itself, since a feature counts only in a build that has the crate asking for it, and does not
  compile where either could still log. The comment at `log` in `Cargo.toml` says more, also how to
  see iroh's logs on your own machine.
- **iroh is pinned exactly, and each move is a change of its own**, in which someone reads again
  what iroh does by default. A major version is moved by hand alone; any other may be proposed by
  Dependabot. The comment at `iroh` in `Cargo.toml` says why.
- **A Tauri crate and its npm package move together:** `tauri` with `@tauri-apps/api`, and a
  `tauri-plugin-…` with its `@tauri-apps/plugin-…`. `tauri build` refuses a pair whose major or
  minor versions differ, and no check of a pull request runs it, so CI runs
  `scripts/check-tauri-versions.sh`, which compares them. Dependabot opens one pull request for
  Tauri's crates and one for its npm packages, never both sides in one. So the first to come fails
  the check until someone moves the other side by hand on its branch. If one side does not come at
  all, five pull requests may be open already for the crates, or for the npm packages: Dependabot
  then proposes nothing more there, and says so only in its own log, under Insights > Dependency
  graph > Dependabot.

### Gradle

The phone app's dependencies are pinned as strictly as the crates and the npm packages. A Gradle
plugin is a program that runs on every computer that builds the app, so this covers plugins too.

- **Versions are exact.** All versions of libraries and plugins are in
  `phone/android/gradle/libs.versions.toml`. The Android SDK's, the NDK among them, are in the root
  `build.gradle.kts`, and Gradle's own is in `gradle/wrapper/gradle-wrapper.properties`.
- **Every file Gradle downloads is held to a SHA-256:** libraries and plugins in
  `gradle/verification-metadata.xml`, Gradle itself in `gradle/wrapper/gradle-wrapper.properties`.
  One that differs, or is not listed, fails the build.
- **After a library or a plugin changed its version**, `pnpm phone:checksums` writes the first of
  the two anew. It goes into the same commit. Each run downloads everything again, and after several
  on one day Maven Central refuses more for about a day.
- **Dependabot's pull request needs that by hand.** It opens one a month for all of Gradle, and
  [cannot renew these checksums](https://github.com/dependabot/dependabot-core/issues/1996). So it
  fails until someone has run the command on its branch and pushed the result.
- **Gradle itself** is moved by Dependabot, its checksum included. By hand its own `wrapper` task
  does it, with the SHA-256 of the `-bin` zip from
  [Gradle's list](https://gradle.org/release-checksums/). Run it twice: the first run changes the
  version, the second has the new version write the wrapper's jar and scripts.

  ```sh
  phone/gradle.sh wrapper --gradle-version <version> --gradle-distribution-sha256-sum <sha256>
  ```

- **Builds ask Google's mirror of Maven Central first**, then Maven Central itself, which answers
  429 (too many requests) to addresses that many computers share, as CI's runners do.
  `pnpm phone:checksums` never asks the mirror: a checksum is taken from what was just downloaded,
  so the first host asked would decide what is trusted. This way the two hosts check each other, and
  a file that differs between them fails the build.
- **Read the diff of the checksums before you push it.** A new version brings a new checksum. A
  checksum that changes while its version does not is a warning sign: someone replaced a file that
  was already published. `pnpm phone:checksums` names each one and fails. Do not renew it away. Find
  out why first.
- **Kotlin stays at the newest version CodeQL reads**
  ([its list](https://github.com/github/codeql/blob/main/docs/codeql/reusables/supported-versions-compilers.rst)),
  also when a newer one is out: with that one the app would not be scanned. **detekt moves with
  it**, since each alpha of detekt 2.0 is built for one version of Kotlin. Dependabot proposes only
  patch versions of Kotlin, and none of detekt.

## Rust and versions

- Edition 2024, on the stable toolchain pinned exactly in `rust-toolchain.toml`, which every
  workflow installs from and Dependabot moves. `rust-version` in `Cargo.toml` is the oldest it
  builds with.
- `swarmed-core`, `swarmed-protocol` and `swarmed-serve` make no promise about their API: they are
  on crates.io only for `swarmed`, and each is required at exactly the workspace's version
  (`=X.Y.Z`, moved by `release-prep.sh`). A version number follows what a release does to the
  `swarmed` command and the data directory alone.

## CI

- **Only GitHub's runners.** The repository is public, and a self-hosted one would run a stranger's
  pull request.
- **Everything the workflows run is pinned**, so a run uses only what a reviewed change chose: an
  action to a commit with its version in a comment, a downloaded binary to its version and SHA-256,
  an `install-action` tool to its version, Node to `.node-version`, pnpm to its version and hash in
  `packageManager`, the JDK to its version, and what Gradle downloads [as above](#gradle). Cargo
  runs `--locked` and `pnpm install` `--frozen-lockfile`. Dependabot moves the actions, crates, npm
  packages, Rust and what the phone app is built with, as far as [Gradle](#gradle) says; tools,
  Node, pnpm, the JDK, and the emulator with its Android move by hand.
- **A download in `ci.yml` is tried again,** with curl's `--retry 3 --retry-all-errors`, so that no
  required check hangs on a single connection. Its SHA-256 is checked after that all the same.
- **The job "Phone app"** runs on `main` always, and on a pull request only if it touches `phone/`
  or something else the app is made of. The job before it, `phone-changes` in `ci.yml`, has the
  list and decides. GitHub counts a skipped job as passed, so "Phone app" can be a required check.
- **That job also tests the app on an emulator**, with its Rust part built as it ships. Starting the
  emulator is tried twice, since GitHub promises nothing about virtual machines on its runners. A
  test is run once: one that passes only at the second try has found something.
- **No build fails on a wrong native library**, so `phone/check-apk.sh` looks at those in both APKs
  ([what it checks](commands.md#the-phone-app)). It alone guards the pages of 16 KB: the emulator's
  memory is in pages of 4 KB, so a library that newer phones refuse passes every test there. No job
  sees the real app, so `pnpm phone:install` runs the script too, before it signs.
- **The steps of `github/codeql-action` move together.** Each is a dependency of its own, and they
  refuse to run at different versions, so Dependabot has them in a group. A step added by hand takes
  the commit that the others have.
- **A language new to the repository** goes into CodeQL's list in `codeql.yml`, with the patterns
  that name its files; a language listed there keeps at least one file. One that CodeQL reads only
  while it is compiled, as Kotlin, also needs steps there that build it.
- **CodeQL does not see the Kotlin code in `:rust`.** It compiles `:app` and `:rust-api` alone, with
  `-PwithoutRust`: `:rust` needs the code that UniFFI writes, and with it all of the app's Rust
  built first. So that module stays as thin as can be. It maps the generated code to `:rust-api` and
  has Android look up names, and nothing else. What decides anything belongs in Rust or in `:app`.
