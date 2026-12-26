# shellcheck shell=bash
#
# Finds the Android SDK. For the scripts beside it, which source it: the folder is in ${sdk} then, and
# sdk_version says which version of a part of it the app is built with.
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

# By the part's name in the build script, such as buildToolsVersion. The one place that has it is
# there, so that a script takes the same tools as the build.
sdk_version() {
    local build found
    build="$(dirname "${BASH_SOURCE[0]}")/android/build.gradle.kts"
    found="$(sed -n "s/^ *$1 = \"\(.*\)\"\$/\1/p" "${build}")"
    if [ -z "${found}" ]; then
        echo "FAIL: no $1 = \"...\" was found in ${build}, which says whose tools to take" >&2
        return 1
    fi
    echo "${found}"
}
