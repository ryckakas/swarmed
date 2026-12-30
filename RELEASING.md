# Releasing

[← Back to README](README.md)

A release ships Swarmed.app, with the `swarmed` command and voice input's recogniser
(`swarmed-dictation`) inside it, from one tag. The command carries the window's files, for
`swarmed serve` (`crates/cli/build.rs`): `scripts/build-release.sh` builds `ui/dist` before it,
and fails if there is none, so a release's `swarmed` always serves the UI.

| Where | What | Made by |
| --- | --- | --- |
| GitHub release | `Swarmed-X.Y.Z-macos-universal.zip` and `.dmg`, each with a `.sha256`; the CHANGELOG section as notes | `release.yml` |
| GitHub release | `Swarmed-X.Y.Z-macos-universal.app.tar.gz` and its `.sig`, and `latest.json`, which installed apps update from | `release.yml` |
| `install.sh` | the zip from the latest release, checked against its `.sha256` | read from `main` |
| `ryckakas/homebrew-tap` | `Casks/swarmed.rb`, from `packaging/homebrew/swarmed.rb` | `release.yml` |
| crates.io | `swarmed-protocol`, `swarmed-core`, `swarmed-serve`, then `swarmed` (the command alone, without the window's files, so its `swarmed serve` refuses to start); `swarmed-app`, `swarmed-webkit`, `swarmed-dictation`, `swarmed-phone`, `swarmed-phone-ffi` and `swarmed-phone-bindgen` are not published | `release.yml` |

## Every release

1. Each pull request with a change a user would notice adds its line under `## [Unreleased]` in
   `CHANGELOG.md`, under Added, Changed, Fixed or Removed.
2. Actions → **Release prep** → Run workflow, with the version (`0.2.0`, no `v`). It runs
   `scripts/release-prep.sh`, which turns the Unreleased entries into the `## [0.2.0]` section and
   sets the version in `Cargo.toml` (the workspace's, and the exact `=0.2.0` required of
   `swarmed-core`, `swarmed-protocol` and `swarmed-serve`) and `Cargo.lock`, then opens the PR
   "chore: release v0.2.0". The version follows the rule at the top of `CHANGELOG.md`: what a
   release does to the `swarmed` command and the data directory, never the API of those three
   crates.
3. Read the notes in that PR and merge it once CI passes. CI then runs again on `main`, on the
   merge commit: once it has passed, `release-tag.yml` sees that the merge moved the version in
   `Cargo.toml` up and tags that commit `v0.2.0`, and `release.yml` does the rest. Nothing is
   released from a commit whose CI failed; rerun the failed run from its page, and the tag
   follows once it passes. A failure that is real needs a fix and a new release PR.

The version is kept in one place, `[workspace.package]` in `Cargo.toml`, and what is tagged is a
merge that moves it up from its first parent's, whatever the branch it came from: a release PR
opened from a branch of your own, after running `scripts/release-prep.sh 0.2.0` there, is tagged
the same way. A merge that leaves the version alone or moves it down, as reverting a release
does, tags nothing. Tagged by hand instead: a release PR from a fork, and one merged by rebasing
several commits with the version moved before the last.

If a job of `release.yml` fails, rerun it from the run's page: what is published already is
skipped. A rerun uses the workflow as it stands at the tag, so a failure in the workflow itself
needs a fix on `main` first. Then, if nothing was published yet, move the tag to the fix's merge
commit once CI has passed on it:
`git push --delete origin vX.Y.Z && git tag vX.Y.Z <commit> && git push origin vX.Y.Z`. A tag
pushed by hand starts `release.yml` the same way.

To try a build before releasing it: `scripts/build-release.sh` writes `target/release-assets`,
and `SWARMED_DOWNLOAD_URL=file://$PWD/target/release-assets SWARMED_VERSION=<version> sh
install.sh` installs from there.

## Once, before the first release

- **The repository is public.** The install script and the cask download from the GitHub
  release, and a private repository's releases need a sign-in.
- **Secrets** (Settings → Secrets and variables → Actions):
  - `RELEASE_PAT`: a fine-grained token on this repository with Contents and Pull requests read
    and write. GitHub starts no workflow for what the default token pushes, so the release PR
    would get no CI and the tag no release.
  - `HOMEBREW_TAP_TOKEN`: a fine-grained token on `ryckakas/homebrew-tap` with Contents read and
    write.
  - `CARGO_REGISTRY_TOKEN`: a crates.io API token with the `publish-new` and `publish-update`
    scopes. Only a token can create a crate crates.io has never seen.
  - `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: the updater's key; see
    below.

## The updater's key

Installed apps update themselves from `latest.json` on the latest release, and install an archive
only if it is signed with this key, the version included. The key is not Apple's, and works with
the ad hoc signing below.

1. Make it once, with a password: `pnpm tauri signer generate -w ~/.tauri/swarmed.key`.
2. Put the public key, the content of `~/.tauri/swarmed.key.pub`, in
   `plugins.updater.pubkey` in `crates/app/tauri.conf.json`. `scripts/build-release.sh` refuses
   to build without it, and fails if the archive it built is signed with any other key.
3. Store the private key and its password as secrets:
   `gh secret set TAURI_SIGNING_PRIVATE_KEY < ~/.tauri/swarmed.key`, then
   `gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
4. Keep a copy of the private key and its password somewhere safe, such as a password manager.

Lose the key and installed apps can take no further update: everyone would have to install by
hand once more, from an app built with a new key. Never change the public key in a release
without that in mind.

## After the first release: trusted publishing

Once a crate exists on crates.io, add a trusted publisher to it (crate → Settings → Trusted
Publishing): owner `ryckakas`, repository `swarmed`, workflow `release.yml`, no environment.
`release.yml` then publishes with a token GitHub's identity buys for that run, and uses
`CARGO_REGISTRY_TOKEN` only when a crate is one crates.io has not seen. Delete that secret and
revoke the token on crates.io, and add it again only for a new crate.

### The first release with `swarmed-protocol`

`swarmed-protocol`, what a host and its phone app say to each other, is such a new crate, and
`swarmed-core` and `swarmed-serve` depend on it. Only the maintainer can do these steps:

1. **Before merging that release PR,** make a crates.io API token with the `publish-new` and
   `publish-update` scopes. If you limit it to some crates, use the pattern `swarmed*`: that run
   publishes all four with it. Store it with `gh secret set CARGO_REGISTRY_TOKEN`.
2. **After the release,** add `swarmed-protocol`'s trusted publisher as above, delete the secret and
   revoke the token.

Without the secret the job "Publish to crates.io" fails before it sends any crate. The GitHub
release and the cask do not wait for it. Set the secret and rerun the job.

`swarmed-phone`, the phone's side, is never published. `swarmed-serve` uses it in its tests alone
and names it by its path, without a version, so cargo leaves it out of the published manifest.
Neither are the two crates that put it into the app, `swarmed-phone-ffi` and
`swarmed-phone-bindgen`, which nothing published uses, nor is `swarmed-webkit`, which is a part of
the app alone.

## Signing

The app is signed ad hoc, not with an Apple Developer ID, and not notarised. Downloaded through a
browser or Homebrew, which marks it as from the internet, macOS stops it the first time it opens
until it is allowed under System Settings → Privacy & Security → Open Anyway; the cask says so
when installed. `install.sh` downloads with curl, which leaves no such mark. Signing and
notarising in `release.yml` needs a Developer ID certificate and an app-specific password as
secrets.

## The phone app's signing key

Android takes an update of an app only if it is signed with the key the app already has, and
uninstalling the app loses its pairings. So the phone app has one key from its first build on. It is
on the maintainer's Mac alone: CI never holds it, and no release carries an APK.
`pnpm phone:install` signs with it. It builds the app's Rust part too, so that Mac also needs the
NDK and Rust's targets for Android. How to install those, and the app, is in
[Building, running and checking](docs/development/commands.md#the-phone-app).

Make it once:

1. Have the password manager make a password of at least 20 letters and digits, and nothing else:
   macOS can print one with other characters in another form, which does not open the key.
2. Make the key. It asks for the password twice (`Enter keystore password:`, then
   `Re-enter new password:`) and shows nothing of what you type. Never give the password as an
   argument: every program on the Mac could read it there.

   ```sh
   mkdir -p ~/.android
   keytool -genkeypair -storetype PKCS12 -keyalg RSA -keysize 4096 -validity 10000 \
       -alias swarmed-phone -dname "CN=Swarmed" -keystore ~/.android/swarmed-phone.p12
   chmod 600 ~/.android/swarmed-phone.p12
   ```

3. Store the password in the keychain. It asks for it twice again (`password data for new item:`,
   then `retype password for new item:`). `-w` stays last, since only there does it ask, and `-T ""`
   means that no program is trusted with the password.

   ```sh
   security add-generic-password -a "$USER" -s "Swarmed phone app signing key" -T "" -w
   ```

4. Keep a copy of `~/.android/swarmed-phone.p12` and of its password in the password manager. On
   another Mac, save the file at the same place, run the `chmod` of step 2, then step 3.

What to know when you use it:

- **macOS asks each time**, in a window that says `security` wants to use what is stored in "Swarmed
  phone app signing key". It may ask for the Mac's password as well. Agents run as the same user as
  you, and could otherwise sign an update to the app on the phone.
- **Press Allow, never Always Allow.** After Always Allow, any program can have the password
  without you being asked. You notice it by macOS no longer asking. To undo it, delete the entry,
  then store it again as in step 3:

  ```sh
  security delete-generic-password -s "Swarmed phone app signing key"
  ```

- **If it asks while you are not running the command, press Deny.** Something else wants the key.
- **Run the command only from a checkout that no agent is working in.** It runs that checkout's code
  and signs what comes out.

Lose the key or its password and the app on the phone can take no further update: it has to be
uninstalled, installed with a new key and paired again.
