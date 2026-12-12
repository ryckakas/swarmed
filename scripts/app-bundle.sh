#!/usr/bin/env bash
#
# Builds Swarmed.app on this Mac from the sources, for this Mac's architecture only, with voice
# input's recogniser in it: the swarmed-dictation program (crates/dictation), which the app
# starts from beside its own executable. pnpm app:build, app:install and app:dmg run it; its
# arguments go on to tauri build, such as --bundles app.
#
#   scripts/app-bundle.sh --bundles app
#
# Tauri puts a program into the bundle when bundle.externalBin names it, and takes it from
# crates/app/binaries/<name>-<target>. It is named here and not in tauri.conf.json, which every
# build of the app crate reads: one that bundles nothing, as cargo test in CI, must not need the
# file. A release carries it the same way (scripts/build-release.sh, tauri.release.conf.json).

set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${root}"

# The target tauri build builds for when given none: this Mac's.
host="$(rustc -vV | sed -n 's/^host: //p')"
if [ -z "${host}" ]; then
    echo "FAIL: rustc -vV names no host" >&2
    exit 1
fi

cargo build --release -p swarmed-dictation
mkdir -p crates/app/binaries
cp target/release/swarmed-dictation "crates/app/binaries/swarmed-dictation-${host}"

pnpm exec tauri build --config '{"bundle":{"externalBin":["binaries/swarmed-dictation"]}}' "$@"

# Only the recogniser needs macOS 13 and links Swift, so that the app runs on older systems.
arch="${host%%-*}"
if [ "${arch}" = aarch64 ]; then
    arch=arm64
fi
scripts/check-minimum-macos.sh "${arch}" target/release/swarmed-app target/release/swarmed-dictation
