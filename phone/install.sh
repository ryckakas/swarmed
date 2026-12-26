#!/usr/bin/env bash
#
# Builds the real phone app from what is checked out, checks the native libraries in it, signs it
# with the maintainer's key and installs it over adb, by cable or Wi-Fi, over the one that is there,
# which keeps its pairings.
#
#   phone/install.sh             # on the phone, if it is the only device connected
#   phone/install.sh <serial>    # on this device, which may be an emulator
#
# Only the maintainer runs it, never an agent: RELEASING.md says how the key is made and kept. Its
# password is in macOS's keychain, and macOS asks each time before it hands it out. From there it
# goes to apksigner through a pipe and nowhere else: not into an argument or the environment, which
# ps shows, nor into a file or a variable, which bash -x shows.
#
# To try a change to this script with a key made for the trial, SWARMED_PHONE_KEY names the key's
# file and SWARMED_PHONE_KEYCHAIN the file of the keychain that holds its password.

set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
app=dev.kauneckas.swarmed
entry="Swarmed phone app signing key"
key="${SWARMED_PHONE_KEY:-${HOME}/.android/swarmed-phone.p12}"
unsigned="${here}/android/app/build/outputs/apk/release/app-release-unsigned.apk"
keychain=()
if [ -n "${SWARMED_PHONE_KEYCHAIN:-}" ]; then
    keychain=("${SWARMED_PHONE_KEYCHAIN}")
fi
guide="\"The phone app's signing key\" in RELEASING.md"
keep="Do not uninstall the app: that loses its pairings."

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

# Ctrl-C ends the program that runs, which would then be reported as having failed.
trap 'exit 130' INT

# Only with -w does this read the password, and only then macOS asks. The + is for macOS's own bash,
# to which an empty array is an unset one.
find_password() {
    /usr/bin/security find-generic-password -s "${entry}" "$@" ${keychain[@]+"${keychain[@]}"}
}

# A line for each device: its serial, a tab and its state. A serial can hold spaces.
devices() {
    "${adb}" devices | awk -F '\t' 'NF == 2'
}

# The state of device $1, or nothing if it is not connected.
state_of() {
    local found state
    devices | while IFS=$'\t' read -r found state; do
        if [ "${found}" = "$1" ]; then
            echo "${state}"
        fi
    done
}

# Sets model and emulator (yes or no) to what device $1 says of itself. Every call names the device,
# so an ANDROID_SERIAL in the environment changes nothing.
#
# The serial does not tell an emulator from a phone: connected over TCP it has an address there, as a
# phone on Wi-Fi does. Which of the two properties it has depends on its Android: 17 has both. The
# model comes last, so that once it is there, so is the answer about the emulator. Without a model,
# the device did not say what it is.
ask_device() {
    local answer kernel="" boot=""
    answer="$("${adb}" -s "$1" shell \
        "getprop ro.kernel.qemu; getprop ro.boot.qemu; getprop ro.product.model" \
        </dev/null 2>/dev/null | tr -d '\r' || true)"
    model=""
    { read -r kernel && read -r boot && read -r model; } <<<"${answer}" || true
    emulator=no
    if [[ "$1" == emulator-* ]] || [ "${kernel}" = 1 ] || [ "${boot}" = 1 ]; then
        emulator=yes
    fi
}

# Device $1 in state $2, as a line for people.
describe() {
    local what state="$2"
    ask_device "$1"
    what="${model}"
    if [ "${emulator}" = yes ]; then
        what="${model:+${model}, }an emulator"
    fi
    case "${state}" in
    device)
        state="ready"
        if [ -z "${what}" ]; then
            state="does not say what it is, so it may be an emulator"
        fi
        ;;
    unauthorized) state="has not allowed this Mac yet: unlock it and answer its question" ;;
    offline) state="does not answer: unplug it and plug it in again, or reconnect it over Wi-Fi" ;;
    esac
    echo "    $1${what:+ (${what})}: ${state}"
}

# Sets serial to the device given or, without one, to the only one there is. That has to be a phone:
# an emulator is another task's as often as not, so it is never picked by itself.
choose_device() {
    local found problem one state
    found="$(devices)"
    if [ -z "${found}" ]; then
        fail "no phone is connected. By cable: is it one that carries data, and is USB debugging on in the phone's Developer options? By Wi-Fi: is Wireless debugging on there, and is the phone paired and connected? See \"The phone app\" in docs/development/commands.md."
    fi
    if [ $# -eq 1 ]; then
        serial="$1"
        if [ "$(state_of "${serial}")" = device ]; then
            return
        fi
        problem="${serial} is not connected, or not ready."
    else
        serial="${found%%$'\t'*}"
        # The whole list is this one line, so nothing else is connected.
        if [ "${found}" = "${serial}"$'\t'device ]; then
            ask_device "${serial}"
            if [ -n "${model}" ] && [ "${emulator}" = no ]; then
                return
            fi
        fi
        problem="it is not clear which device to install on: only a phone that is ready, with nothing else connected, is taken by itself."
    fi
    {
        echo "FAIL: ${problem} Connected now:"
        while IFS=$'\t' read -r one state; do
            describe "${one}" "${state}"
        done <<<"${found}"
        echo "Once the one you want is ready, name it: pnpm phone:install '<serial>'"
    } >&2
    exit 1
}

# Said before the build and again when it signs, since the build's output pushes the first out of
# sight: nobody is to sign with another key without seeing it.
say_settings() {
    if [ -n "${SWARMED_PHONE_KEY:-}" ]; then
        echo "SWARMED_PHONE_KEY is set: this signs with the key in ${key}"
    fi
    if [ -n "${SWARMED_PHONE_KEYCHAIN:-}" ]; then
        echo "SWARMED_PHONE_KEYCHAIN is set: the key's password comes from ${SWARMED_PHONE_KEYCHAIN}"
    fi
}

# Writes the signed app to ${work}/app.apk.
sign() {
    local ended words
    set +e
    find_password -w </dev/null 2>"${work}/security" |
        "${apksigner}" sign --ks "${key}" --ks-pass stdin \
            --in "${unsigned}" --out "${work}/app.apk" >/dev/null 2>"${work}/apksigner"
    ended=("${PIPESTATUS[@]}")
    set -e
    # 141 is a password handed out to an apksigner that had ended already: then that is what failed.
    if [ "${ended[0]}" -ne 0 ] && [ "${ended[0]}" -ne 141 ]; then
        words="$(cat "${work}/security")"
        fail "macOS did not hand out the key's password, so nothing is signed or installed. It asks in a window: run this where you can see one, and press Allow.${words:+ Its own words: ${words}}"
    fi
    # Without the lines that only say where in apksigner's code it happened.
    grep -vE '^[[:space:]]*(at |\.\.\. )' "${work}/apksigner" >&2 || true
    if [ "${ended[1]}" -ne 0 ]; then
        fail "apksigner could not sign the app, so nothing is installed. Its own words are above. Is the password in the keychain the one of ${key}?"
    fi
}

# Nothing if the phone does not name it.
installed_version() {
    "${adb}" -s "${serial}" shell dumpsys package "${app}" </dev/null | tr -d '\r' |
        awk -F = '/^ *versionName=/ && !seen { print $2; seen = 1 }' || true
}

install_app() {
    local said version
    if said="$("${adb}" -s "${serial}" install -r "${work}/app.apk" 2>&1)"; then
        return
    fi
    case "${said}" in
    *INSTALL_FAILED_VERSION_DOWNGRADE*)
        version="$(installed_version)"
        fail "${name} has a newer version of the app${version:+, ${version},} than this checkout. Bring the checkout up to date and run this again. ${keep}"
        ;;
    *INSTALL_FAILED_UPDATE_INCOMPATIBLE*)
        fail "the app on ${name} is signed with another key than ${key}, and takes updates only from its own. ${keep}"
        ;;
    *INSTALL_FAILED_USER_RESTRICTED* | *INSTALL_FAILED_ABORTED* | *INSTALL_FAILED_VERIFICATION_FAILURE*)
        fail "${name} did not allow the install. If it asks on its screen, run this again and answer there. Some makers' phones also have a protection of their own against installing over USB: turn it off in the phone's settings for the install, and on again afterwards. adb's own words: ${said}"
        ;;
    *) fail "adb could not install the app on ${name}. Its own words: ${said}" ;;
    esac
}

if [ $# -gt 1 ] || [[ "${1-serial}" == "" || "${1-serial}" == -* ]]; then
    fail "usage: pnpm phone:install [serial]  (the serials: adb devices)"
fi

[ "$(uname -s)" = Darwin ] ||
    fail "this runs only on a Mac: the signing key's password is in macOS's keychain"
[ -f "${key}" ] ||
    fail "the signing key is not in ${key}. ${guide} says how to make it, or put its copy back."
find_password >/dev/null 2>&1 ||
    fail "the signing key's password is not in ${SWARMED_PHONE_KEYCHAIN:-the keychain}, as \"${entry}\". ${guide} says how to store it."

# shellcheck source=phone/sdk.sh
source "${here}/sdk.sh"
build_tools="$(sdk_version buildToolsVersion)"
adb="${sdk}/platform-tools/adb"
apksigner="${sdk}/build-tools/${build_tools}/apksigner"
[ -x "${adb}" ] ||
    fail "there is no adb in ${sdk}. Install it: sdkmanager \"platform-tools\""
[ -x "${apksigner}" ] ||
    fail "there is no apksigner ${build_tools} in ${sdk}. Install it: sdkmanager \"build-tools;${build_tools}\""

choose_device "$@"
ask_device "${serial}"
name="${model:-a device} (${serial})"
echo "Building the phone app for ${name}."
say_settings
# So that only what this build makes is signed.
rm -f "${unsigned}"
"${here}/gradle.sh" :app:assembleRelease
[ -f "${unsigned}" ] ||
    fail "the build did not make ${unsigned}, so nothing is signed"
# CI checks the APKs that it builds itself. This one goes to a real phone, which can be the first
# device it meets with memory in pages of 16 KB.
"${here}/check-apk.sh" "${unsigned}" ||
    fail "the APK did not pass phone/check-apk.sh, so nothing is signed"

[ "$(state_of "${serial}")" = device ] ||
    fail "${name} is not connected any more, so nothing is signed. Connect it and run this again."

work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT

say_settings
echo "macOS now asks for the signing key's password, which goes to ${apksigner}. Press Allow, not Always Allow: after that, any program could sign with the key unasked."
sign
echo "Installing it on ${name}. If the phone asks, answer on its screen."
install_app
version="$(installed_version)"
echo "OK: ${version:+version }${version:-the app} is on ${name}"
