#!/usr/bin/env bash
#
# Checks, in programs about to be bundled, that voice input's recogniser is the only one that
# needs macOS 13: that swarmed-dictation is built for macOS 13 and takes Swift from the system,
# and that every other program links no Swift and runs on older systems. A deployment target set
# for the whole repository, or Swift linked into the app, would otherwise make all of Swarmed
# need macOS 13 again, unseen (crates/dictation/build.rs says why the recogniser alone does).
#
#   scripts/check-minimum-macos.sh <arch> <program>...
#
# <arch> is arm64 or x86_64, checked in a universal program as in a thin one. Each program is
# checked by its name. scripts/build-release.sh and scripts/app-bundle.sh run it.

set -euo pipefail

# The oldest macOS the recogniser runs on: crates/dictation/build.rs builds it for this.
recogniser=13

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

if [ "$#" -lt 2 ]; then
    echo "usage: scripts/check-minimum-macos.sh <arch> <program>..." >&2
    exit 2
fi
arch="$1"
shift

# The oldest macOS a program runs on, from its load commands on stdin: LC_BUILD_VERSION's minos,
# or LC_VERSION_MIN_MACOSX's version, which a linker writes instead for one older than 10.14.
minimum() {
    awk '
        $1 == "cmd" { build = ($2 == "LC_BUILD_VERSION"); old = ($2 == "LC_VERSION_MIN_MACOSX") }
        build && $1 == "minos" { print $2; exit }
        old && $1 == "version" { print $2; exit }
    '
}

for program in "$@"; do
    [ -f "${program}" ] || fail "no ${program} to check"
    # Asked for an architecture a file lacks, otool prints nothing and succeeds.
    libraries="$(otool -arch "${arch}" -L "${program}")"
    commands="$(otool -arch "${arch}" -l "${program}")"
    if [ -z "${libraries}" ] || [ -z "${commands}" ]; then
        fail "${program} has no ${arch} part"
    fi
    oldest="$(minimum <<<"${commands}")"
    [ -n "${oldest}" ] || fail "${program} names no oldest macOS for ${arch}"

    case "$(basename "${program}")" in
    swarmed-dictation)
        if grep -q '@rpath/libswift' <<<"${libraries}"; then
            fail "${program} loads Swift through @rpath for ${arch}, and would stop as it starts: build it for macOS ${recogniser}"
        fi
        [ "${oldest}" = "${recogniser}.0" ] ||
            fail "${program} is built for macOS ${oldest} for ${arch}, not ${recogniser}.0 (crates/dictation/build.rs)"
        ;;
    *)
        if grep -q libswift <<<"${libraries}"; then
            fail "${program} links Swift for ${arch}: only swarmed-dictation may, or all of Swarmed needs macOS ${recogniser}"
        fi
        [ "${oldest%%.*}" -lt "${recogniser}" ] ||
            fail "${program} needs macOS ${oldest} for ${arch}: only swarmed-dictation may need ${recogniser}"
        ;;
    esac
done
