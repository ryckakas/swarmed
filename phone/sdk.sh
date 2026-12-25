# shellcheck shell=bash
#
# Finds the Android SDK. For the scripts beside it, which source it: the folder is in ${sdk} then.
#
# It looks where Gradle looks and in the same order, so that a tool taken from there is of the SDK
# that Gradle builds with: sdk.dir in phone/android/local.properties, which Android Studio writes,
# then ANDROID_HOME, then ANDROID_SDK_ROOT. When none of them is set, it is the place where Android
# Studio puts it, and ANDROID_HOME says so to Gradle.

sdk=""
properties="$(dirname "${BASH_SOURCE[0]}")/android/local.properties"
if [ -f "${properties}" ]; then
    # Gradle also takes spaces around the =, a colon, or a space alone. Android Studio writes a
    # backslash before some characters, such as a colon.
    sdk="$(sed -nE 's/^[[:space:]]*sdk\.dir([[:space:]]*[=:]|[[:space:]])[[:space:]]*//p' \
        "${properties}" | sed 's/\\\(.\)/\1/g')"
fi
sdk="${sdk:-${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}}"

if [ -z "${sdk}" ]; then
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
