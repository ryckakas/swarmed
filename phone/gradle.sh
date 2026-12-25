#!/usr/bin/env bash
#
# Runs Gradle for the phone app, from any folder: phone/android's own wrapper with that project,
# and with the arguments given.
#
#   phone/gradle.sh :app:assembleDebug
#
# Gradle finds the Android SDK by sdk.dir in phone/android/local.properties, which Android Studio
# writes, or by ANDROID_HOME or ANDROID_SDK_ROOT. When none of them is set, this names the place where
# Android Studio puts it, so that a shell that was never told about Android will do.
# The pnpm phone: commands and phone/renew-checksums.sh go through it.

set -euo pipefail

project="$(cd "$(dirname "${BASH_SOURCE[0]}")/android" && pwd)"

if [ -z "${ANDROID_HOME:-}" ] && [ -z "${ANDROID_SDK_ROOT:-}" ] &&
    ! grep -qs '^sdk\.dir=' "${project}/local.properties"; then
    case "$(uname -s)" in
    Darwin) sdk="${HOME}/Library/Android/sdk" ;;
    *) sdk="${HOME}/Android/Sdk" ;;
    esac
    if [ ! -d "${sdk}" ]; then
        echo "FAIL: there is no Android SDK in ${sdk}: set ANDROID_HOME to the folder it is in" >&2
        exit 1
    fi
    export ANDROID_HOME="${sdk}"
fi

exec "${project}/gradlew" -p "${project}" "$@"
