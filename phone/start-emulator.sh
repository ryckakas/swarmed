#!/usr/bin/env bash
#
# Starts an Android emulator without a window, for CI alone. A person's computer may have another
# one running, and this takes the first one's port without asking whose it is.
#
#   phone/start-emulator.sh <folder>
#
# The folder holds what Google's two archives unpack to: emulator/, and the system image in x86_64/.
# The device is made in there as well. When this ends well, the emulator runs on as emulator-5554
# and takes an app.
#
# GitHub lets a runner run a virtual machine and promises nothing about it. So a start that fails is
# tried once more, with a new device, and the log says how long each one took. That is for the start
# alone: a test that fails is not run again.

set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
port=5554
serial="emulator-${port}"
starts=2
# How many seconds one start may take.
limit=180

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

[ "${CI:-}" = true ] ||
    fail "this is for CI alone. On your own computer start an emulator with Android Studio."
if [ $# -ne 1 ] || [ ! -x "$1/emulator/emulator" ] || [ ! -d "$1/x86_64" ]; then
    fail "usage: phone/start-emulator.sh <folder with emulator/ and x86_64/ in it>"
fi
folder="$(cd "$1" && pwd)"

# shellcheck source=phone/sdk.sh
source "${here}/sdk.sh"
adb="${sdk}/platform-tools/adb"

# Written by hand, since Google's avdmanager is deprecated, and the one that is on a runner changes
# with the runner. The screen is as wide as most phones' in Android's own units, in few pixels: a
# runner has no graphics card, so its processor draws each one.
make_device() {
    rm -rf "${folder}/avd"
    mkdir -p "${folder}/avd/ci.avd"
    cat >"${folder}/avd/ci.ini" <<INI
path=${folder}/avd/ci.avd
target=android-36
INI
    cat >"${folder}/avd/ci.avd/config.ini" <<INI
abi.type=x86_64
disk.dataPartition.size=4G
hw.cpu.arch=x86_64
hw.cpu.ncore=4
hw.keyboard=yes
hw.lcd.density=320
hw.lcd.height=1600
hw.lcd.width=720
hw.mainKeys=no
hw.ramSize=4096
hw.sdCard=no
image.sysdir.1=${folder}/x86_64/
INI
}

# What the device answers, or nothing. It has a time limit of its own, since adb waits for ever for
# a device that hangs.
ask() {
    timeout 10 "${adb}" -s "${serial}" shell "$@" </dev/null 2>/dev/null | tr -d '\r' || true
}

# Android says that it has booted a little before it takes an app.
is_ready() {
    [ "$(ask getprop sys.boot_completed)" = 1 ] && [[ "$(ask pm path android)" == package:* ]]
}

# Starts the emulator, as the leader of a group of its own so that stop ends all it started, and
# waits for it. If that fails, why says what was wrong.
start() {
    local until=$((SECONDS + limit))
    make_device
    # -accel on has it fail at once without KVM, where it would otherwise be too slow to be of use.
    ANDROID_AVD_HOME="${folder}/avd" setsid "${folder}/emulator/emulator" -avd ci -port "${port}" \
        -accel on -gpu software -no-window -no-audio -no-boot-anim -no-snapshot -no-metrics \
        </dev/null >"${log}" 2>&1 &
    pid=$!
    # Or bash writes a line of its own into the log when stop ends it.
    disown "${pid}"
    while [ "${SECONDS}" -lt "${until}" ]; do
        if ! kill -0 "${pid}" 2>/dev/null; then
            why="it ended by itself"
            return 1
        fi
        if is_ready; then
            return 0
        fi
        sleep 1
    done
    why="it was not ready after ${limit} s"
    return 1
}

# So that the next start finds the ports free.
stop() {
    kill -- "-${pid}" 2>/dev/null || true
    for _ in {1..10}; do
        if ! kill -0 -- "-${pid}" 2>/dev/null; then
            return
        fi
        sleep 1
    done
    kill -9 -- "-${pid}" 2>/dev/null || true
}

for try in $(seq "${starts}"); do
    log="${folder}/emulator-${try}.log"
    began="${SECONDS}"
    if start; then
        echo "OK: ${serial} was ready $((SECONDS - began)) s after start ${try} of ${starts}"
        exit 0
    fi
    # Where the run's own page shows it, so that starts that fail are noticed before they add up.
    echo "::warning::Start ${try} of ${starts} of the emulator failed after $((SECONDS - began)) s: ${why}"
    echo "What it said:"
    sed 's/^/    /' "${log}"
    stop
done
fail "the emulator did not start"
