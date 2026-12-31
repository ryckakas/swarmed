#!/usr/bin/env bash
#
# Installs the phone app's test build on one device and runs there the tests that need a real
# Android: that the screen shows, and that the app reaches its Rust side.
#
#   pnpm phone:device-test '<serial>'    # builds both APKs first
#   phone/device-test.sh <serial>        # takes them as they were built last
#
# The second is for CI, which tests the very APKs it checked. Anybody else could test an old build
# with it and not notice.
#
# The device is always named. Gradle's own task for this, connectedAndroidTest, takes every one that
# is connected, a phone that somebody uses among them. A test that fails is not run again.

set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
app=dev.kauneckas.swarmed.dev
runner="${app}.test/androidx.test.runner.AndroidJUnitRunner"
built="${here}/android/app/build/outputs/apk"
apks=("${built}/debug/app-debug.apk" "${built}/androidTest/debug/app-debug-androidTest.apk")

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

if [ $# -ne 1 ] || [[ "$1" == "" || "$1" == -* ]]; then
    fail "usage: pnpm phone:device-test '<serial>', which builds first, or phone/device-test.sh <serial>, which takes what was built last  (the serials: adb devices)"
fi
serial="$1"

# shellcheck source=phone/sdk.sh
source "${here}/sdk.sh"
adb="${sdk}/platform-tools/adb"
[ -x "${adb}" ] ||
    fail "there is no adb in ${sdk}. Install it: sdkmanager \"platform-tools\""

for apk in "${apks[@]}"; do
    [ -f "${apk}" ] ||
        fail "there is no ${apk}. This builds it first: pnpm phone:device-test '${serial}'"
done
state="$("${adb}" -s "${serial}" get-state 2>&1 || true)"
[ "${state}" = device ] ||
    fail "${serial} is not connected, or not ready: ${state}"

work="$(mktemp -d)"
flags=/data/local/tmp/webview-command-line
flagged=
pinned=
nobody=cb05c9fac26332f9abc5f4f50b47e39edab18bd5afa645edefa27f5b527c57d2

# What the tests do to the phone they take back themselves. This is for a run that breaks off: the app
# may go on without anybody who listens, so it ends first.
cleanup() {
    "${adb}" -s "${serial}" shell am force-stop "${app}" </dev/null || true
    if [ -n "${pinned}" ]; then
        # The PIN of PhoneWithPin.kt.
        "${adb}" -s "${serial}" shell locksettings clear --old 1234 </dev/null >/dev/null || true
        # And the host that nobody is, by the one name that its file ever has.
        "${adb}" -s "${serial}" shell "run-as ${app} sh -c 'rm -f no_backup/hosts/${nobody}*'" \
            </dev/null 2>/dev/null || true
    fi
    # The app's own lock, as LockIsOff.kt found it. An empty file says that there was none.
    "${adb}" -s "${serial}" shell "run-as ${app} sh -c 'cd no_backup && [ -e lock-before-the-tests ] || exit 0
        if [ -s lock-before-the-tests ]; then mv lock-before-the-tests lock; else rm -f lock lock-before-the-tests; fi'" \
        </dev/null 2>/dev/null || true
    if [ -n "${flagged}" ]; then
        "${adb}" -s "${serial}" shell rm -f "${flags}" </dev/null || true
    fi
    rm -rf "${work}"
}
trap cleanup EXIT

for apk in "${apks[@]}"; do
    echo "Installing ${apk##*/}, built at $(date -r "${apk}" '+%Y-%m-%d %H:%M:%S')"
    said="$("${adb}" -s "${serial}" install -r "${apk}" 2>&1)" ||
        fail "adb could not install it on ${serial}. Its own words: ${said}"
done

# What WebView goes by from the start of the app, where the first word counts as its own name:
#
# - A WebView before 152 goes by the lists of what a page and its frames may connect to as well.
# - A name below reach.example, which nobody can have, is the device itself, where the tests have the
#   servers of their MCP apps. No other name is found, and no name server is ever asked for one.
#
# Flags that somebody else has set there stay, and a phone that is no test image reads none.
features=ConnectionAllowlists,OverrideConnectionAllowlistOriginTrial
names='MAP *.reach.example 127.0.0.1, EXCLUDE 127.0.0.1, MAP * ~NOTFOUND'
debuggable="$("${adb}" -s "${serial}" shell getprop ro.debuggable </dev/null | tr -d '\r')"
if [ "${debuggable}" = 1 ]; then
    if "${adb}" -s "${serial}" shell "[ -e ${flags} ]" </dev/null; then
        echo "The WebView keeps the flags that are set on ${serial} already"
    else
        flagged=yes
        "${adb}" -s "${serial}" shell \
            "echo '_ --enable-features=${features} --host-resolver-rules=\"${names}\"' >${flags}" </dev/null
    fi
fi

# Behind a dark or locked screen Android stops the app's own, and a test of it would wait for ever.
"${adb}" -s "${serial}" shell "input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard" </dev/null

# am ends with 0 also when tests fail or the app crashes, so only what it prints counts. -r has it
# print each test's result as a number: 1 as it starts, 0 when it passed, anything else when it did
# not, one that was left out included. A 2 is no result, but something that a test has printed here.
# A run that came to its end says INSTRUMENTATION_CODE: -1.
#
# Each run is a process of its own. The arguments are am's, such as those that name a class.
run() {
    local began how=0
    began="$("${adb}" -s "${serial}" shell "date '+%m-%d %H:%M:%S.000'" </dev/null | tr -d '\r')"
    "${adb}" -s "${serial}" shell am instrument -w -r "$@" "${runner}" </dev/null 2>&1 |
        tr -d '\r' >"${work}/said" || true

    awk '
        /^INSTRUMENTATION_STATUS: class=/ { class = substr($0, 31) }
        /^INSTRUMENTATION_STATUS: test=/ { test = substr($0, 30) }
        /^INSTRUMENTATION_STATUS: numtests=/ { expected = substr($0, 34) + 0 }
        /^INSTRUMENTATION_STATUS: said=/ { print "          " substr($0, 30) }
        /^INSTRUMENTATION_STATUS: stack=/ { stack = "\n" substr($0, 31); in_stack = 1; next }
        /^INSTRUMENTATION_/ { in_stack = 0 }
        in_stack { stack = stack "\n" $0 }
        /^INSTRUMENTATION_STATUS_CODE: 2$/ { next }
        /^INSTRUMENTATION_STATUS_CODE: 1$/ { running = class "#" test; next }
        /^INSTRUMENTATION_STATUS_CODE: / && class != "" {
            result = "FAILED  "
            if ($2 == 0) {
                result = "passed  "
                passed++
            } else if ($2 == -3 || $2 == -4) {
                result = "LEFT OUT  "
            }
            print result class "#" test stack
            running = stack = ""
        }
        /^INSTRUMENTATION_CODE: -1$/ { ended = 1 }
        END {
            print passed + 0 " of " expected + 0 " tests passed"
            if (!ended) {
                print "The run broke off" (running == "" ? "" : " in " running)
                exit 2
            }
            exit passed == 0 || passed != expected
        }' "${work}/said" || how=$?
    if [ "${how}" -gt 1 ]; then
        echo "What it said last:"
        tail -n 20 "${work}/said"
        echo "What Android wrote down of crashes since it began:"
        "${adb}" -s "${serial}" logcat -d -b crash -T "${began}" </dev/null || true
    fi
    [ "${how}" -eq 0 ] || fail "not every test passed on ${serial}"
}

# These need a process of their own each: see there. The rest would find the app open already.
locks=dev.kauneckas.swarmed.lock.LockOnAndroidTest
run -e notClass "${locks}"

# WebView deletes what a forgotten host's page kept only in a process that has not used it. So this
# class leaves something behind for a second one, which fails if it finds nothing to delete.
again=dev.kauneckas.swarmed.page.KeptApartTest
echo "Once more in a new process, for what goes only at the app's next start: ${again##*.}"
run -e second_run true -e class "${again}"

# They set a PIN where there is no screen lock, and only on an emulator. Where there is one, it is not
# theirs, and nothing here may try to take it away.
hardware="$("${adb}" -s "${serial}" shell getprop ro.hardware </dev/null | tr -d '\r')"
if [[ "${hardware}" == ranchu || "${hardware}" == goldfish ]] &&
    "${adb}" -s "${serial}" shell locksettings verify </dev/null | grep -q 'verified successfully'; then
    pinned=yes
fi
for test in \
    without_a_recent_unlock_the_app_is_closed_until_the_pin_in_android_s_dialog \
    the_phone_s_unlock_opens_the_app_by_its_key_and_nobody_is_asked; do
    echo "In a new process: ${test}"
    run -e by_itself true -e class "${locks}#${test}"
done
pinned=

echo "OK: every test passed on ${serial}"
