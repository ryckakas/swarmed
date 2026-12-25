#!/usr/bin/env bash
#
# Runs Gradle for the phone app, from any folder: phone/android's own wrapper with that project,
# and with the arguments given.
#
#   phone/gradle.sh :app:assembleDebug
#
# Gradle finds the Android SDK by sdk.dir in phone/android/local.properties, which Android Studio
# writes, or by ANDROID_HOME or ANDROID_SDK_ROOT. When none of them is set, phone/sdk.sh names the
# place where Android Studio puts it, so that a shell that was never told about Android will do.
# The pnpm phone: commands and phone/renew-checksums.sh go through it.

set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
project="${here}/android"

# shellcheck source=phone/sdk.sh
source "${here}/sdk.sh"

exec "${project}/gradlew" -p "${project}" "$@"
