#!/usr/bin/env bash
#
# Writes phone/android/gradle/verification-metadata.xml anew: the SHA-256 of every library and
# plugin that Gradle takes for the phone app, and of the files that describe them. Gradle uses
# nothing that is not in there, so this runs after each change of a version.
#
#   phone/renew-checksums.sh
#
# What it writes is what was downloaded just now, so it proves nothing about a version that is new:
# read the diff, which names each file that changed. A version that was there before and now has
# another checksum is the one thing this can tell by itself, and it fails on it.
#
# From an empty file, since Gradle only ever adds to it and would keep what nothing uses any more.
# And from a Gradle home of its own, thrown away afterwards: Gradle writes down only what it had to
# look at, and with everything already in its cache it can leave out files that a computer with an
# empty one, such as CI's, asks for.
#
# So each run downloads everything, and all of Maven Central's part from Maven Central itself: why
# its mirror is left out is in settings.gradle.kts. After several runs on one day Maven Central
# refuses more for about a day.

set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${root}"
file=phone/android/gradle/verification-metadata.xml

home="$(mktemp -d)"
previous="${home}/previous.xml"
# Gradle's daemon may still write in there as it stops, and then rm finds a folder that is not
# empty. What stays in the end is one folder too many, and no reason to call a good result a
# failure.
throw_away() {
    for _ in 1 2 3 4 5 6; do
        if rm -rf "${home}" 2>/dev/null; then
            return
        fi
        sleep 1
    done
    echo "This folder could not be deleted, and nothing needs it any more: ${home}" >&2
}
finish() {
    if [ -f "${previous}" ] && [ ! -f "${file}" ]; then
        mv "${previous}" "${file}"
        echo "FAIL: the checksums were not renewed, and are as they were" >&2
    fi
    throw_away
}
trap finish EXIT

if [ -f "${file}" ]; then
    mv "${file}" "${previous}"
fi

# Gradle itself is checked by the wrapper, so the one that is there already will do.
wrapper="${GRADLE_USER_HOME:-${HOME}/.gradle}/wrapper"
if [ -d "${wrapper}" ]; then
    ln -s "${wrapper}" "${home}/wrapper"
fi

# Every task again, whatever is up to date: some libraries are asked for only as a task runs.
built=yes
GRADLE_USER_HOME="${home}" phone/gradle.sh -PwithoutMirror \
    --no-daemon --rerun-tasks --no-configuration-cache \
    --write-verification-metadata sha256 --continue \
    check :app:assembleDebug :app:assembleDebugAndroidTest :app:assembleRelease \
    :app:compileDebugKotlin aapt2ForEveryPlatform ||
    built=no

if [ ! -f "${file}" ]; then
    exit 1
fi

replaced=""
if [ -f "${previous}" ]; then
    replaced="$(awk -F '"' '
        /<component / { component = $2 ":" $4 ":" $6 }
        /<artifact / { artifact = component " " $2 }
        /<sha256 / && FILENAME == ARGV[1] { before[artifact] = $2 }
        /<sha256 / && FILENAME == ARGV[2] && artifact in before && before[artifact] != $2 {
            print "    " artifact
        }' "${previous}" "${file}")"
fi

# The new file stays all the same: a new version can break a check, which nobody could mend without
# a file that lets the new version be used.
undo="The last committed file comes back with: git restore ${file}"
if [ "${built}" = no ]; then
    echo "FAIL: ${file} is written anew, but by a build that failed, so files may be missing from it: mend the build and run this again. ${undo}" >&2
fi
if [ -n "${replaced}" ]; then
    echo "FAIL: these have another checksum under the same version, so somebody replaced a file that was already published. Find out why before you go on. ${undo}" >&2
    echo "${replaced}" >&2
fi
if [ "${built}" = no ] || [ -n "${replaced}" ]; then
    exit 1
fi

echo "OK: ${file} is written anew. Read what changed: git diff ${file}"
