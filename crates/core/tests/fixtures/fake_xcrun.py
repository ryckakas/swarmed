#!/usr/bin/env python3
"""A stand-in `xcrun` for the device tests: enough of `xcrun simctl` to make, boot, stop and
delete simulators.

Installed in a folder of its own, found there as Swarmed finds `xcrun`. What its simulators are
is kept beside it in `simctl.json`, so every run of it, and only this test's, sees the same
ones. Each call is written into `xcrun-calls` beside it, one JSON list each.

It answers:

- `simctl list [-j] [devices|devicetypes|runtimes|pairs] [<search term>|available]`, as
  `simctl` reads it: one section or all, and a word after it, or a first word that names no
  section, a search term (case ignored) over the names listed, so that a second section named
  lists nothing of the first;
- `simctl create <name> <device type> [<runtime>]`, printing the new UDID; without a runtime,
  on the newest iOS installed;
- `simctl bootstatus <udid> -b`, which boots it and waits until it has, as `simctl` does: a
  simulator found booted needs nothing; one found shut down is booted, and stays `Booting` for
  a while; any other is refused (exit 149, "Unable to boot device in current state: ..."), and
  so is one booted or booting by the time the boot is asked for. Once it booted, it waits for
  as long as the simulator does not run, even when it was shut down meanwhile, as `simctl` is
  reported to: up to a minute, for a test that never ends it;
- `simctl boot <udid>`, booting it at once as a tool such as `xcodebuild` does, and
  `simctl shutdown <udid>`, of one booted or booting, which stays `Shutting Down` for a while
  after it answers; each refused as `simctl` refuses it in any other state (exit 149);
- `simctl delete <udid>`.

What lasts a while is written with the time it ends (`_until`) and what it is then (`_then`),
and is past once that time is: every call reads it so, and nothing runs in between. These are
left out of what is listed. A test makes a simulator unavailable, as one whose runtime was
removed, by writing `isAvailable: false` (and an `availabilityError`) on it, and dropping the
runtime: such a one is still listed, and never boots.

Files beside it change what it does:

- `no-simctl` has it answer as `xcrun` does on a Mac without Xcode (exit 72);
- `boot-fails` has every boot fail, `list-fails` every `simctl list`;
- `slow-boot` has a boot wait the seconds it holds once it found the simulator shut down,
  before it asks for the boot, with the simulator still shut down and other calls answered
  meanwhile: another may boot it then;
- `boot-takes` holds how many seconds a boot stays `Booting` (0.2 without it), and
  `slow-shutdown` how many seconds a shutdown stays `Shutting Down` (none without it).
"""

import contextlib
import fcntl
import json
import sys
import time
import uuid
from pathlib import Path

HERE = Path(__file__).resolve().parent
STATE = HERE / "simctl.json"
LOCK = HERE / "simctl.lock"

IPHONE = "com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro"
IOS_27 = "com.apple.CoreSimulator.SimRuntime.iOS-27-0"
IOS_26 = "com.apple.CoreSimulator.SimRuntime.iOS-26-2"

# How long `bootstatus` waits for a simulator that does not run, at most.
WAITS_AT_MOST = 60.0

FIRST = {
    "devicetypes": [
        {"productFamily": "iPhone", "identifier": IPHONE, "name": "iPhone 17 Pro"},
        {
            "productFamily": "iPad",
            "identifier": "com.apple.CoreSimulator.SimDeviceType.iPad-Air-13",
            "name": "iPad Air 13-inch",
        },
        {
            "productFamily": "Apple Watch",
            "identifier": "com.apple.CoreSimulator.SimDeviceType.Apple-Watch-Ultra-3",
            "name": "Apple Watch Ultra 3",
        },
    ],
    "runtimes": [
        {"platform": "iOS", "identifier": IOS_26, "name": "iOS 26.2", "version": "26.2", "isAvailable": True},
        {"platform": "iOS", "identifier": IOS_27, "name": "iOS 27.0", "version": "27.0", "isAvailable": True},
        {
            "platform": "watchOS",
            "identifier": "com.apple.CoreSimulator.SimRuntime.watchOS-12-0",
            "name": "watchOS 12.0",
            "version": "12.0",
            "isAvailable": True,
        },
    ],
    "devices": {IOS_27: [], IOS_26: []},
}


def fail(said, code=1):
    print(said, file=sys.stderr)
    sys.exit(code)


@contextlib.contextmanager
def held():
    """The state, read and settled, under the lock every run of it takes."""
    with open(LOCK, "w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        state = json.loads(STATE.read_text()) if STATE.exists() else FIRST
        if settle(state):
            save(state)
        yield state


def save(state):
    STATE.write_text(json.dumps(state))


def settle(state):
    """Moves every simulator whose change has had its time on to what it is then, and says
    whether one was, so that `simctl.json` read as it is says the same."""
    now = time.time()
    moved = False
    for devices in state["devices"].values():
        for device in devices:
            if "_until" in device and now >= device["_until"]:
                device["state"] = device.pop("_then")
                del device["_until"]
                moved = True
    return moved


def passing(device, through, seconds, then):
    """Has `device` be `through` for `seconds`, and `then` after; `then` at once for none."""
    device.pop("_until", None)
    device.pop("_then", None)
    if seconds <= 0:
        device["state"] = then
        return
    device["state"] = through
    device["_until"] = time.time() + seconds
    device["_then"] = then


def seconds_in(name, otherwise):
    path = HERE / name
    return float(path.read_text()) if path.exists() else otherwise


def find(state, udid):
    for runtime, devices in state["devices"].items():
        for device in devices:
            if device["udid"] == udid:
                return runtime, device
    return None, None


def found(state, args):
    """The simulator the first of `args` names, or the failure `simctl` gives for none."""
    udid = args[0] if args else ""
    _, device = find(state, udid)
    if device is None:
        fail(f"Invalid device: {udid}", 148)
    return device


SECTIONS = ["devices", "devicetypes", "runtimes", "pairs"]
USAGE = "Usage: simctl list [-j | --json] [-v] [devices|devicetypes|runtimes|pairs] [<search term>|available]"


def matches(item, term):
    if term == "available":
        return item.get("isAvailable", True)
    return any(term.lower() in str(item.get(key, "")).lower() for key in ("name", "udid"))


def shown(device):
    return {key: value for key, value in device.items() if not key.startswith("_")}


def section_of(state, section, term):
    value = state.get(section, {} if section in ("devices", "pairs") else [])
    if section == "devices":
        return {
            runtime: [shown(one) for one in devices if term is None or matches(one, term)]
            for runtime, devices in value.items()
        }
    if term is None:
        return value
    if section == "pairs":
        return {}
    return [one for one in value if matches(one, term)]


def listed(state, words):
    words = [word for word in words if word not in ("-j", "--json", "-v")]
    sections = SECTIONS
    if words and words[0] in SECTIONS:
        sections, words = [words[0]], words[1:]
    if len(words) > 1:
        fail(USAGE, 64)
    term = words[0] if words else None
    print(json.dumps({section: section_of(state, section, term) for section in sections}, indent=2))


def newest_ios(state):
    runtimes = [one for one in state["runtimes"] if one["platform"] == "iOS" and one.get("isAvailable", True)]
    runtimes.sort(key=lambda one: [int(part) for part in one["version"].split(".")])
    return runtimes[-1]["identifier"] if runtimes else None


def create(state, args):
    if len(args) < 2:
        fail("Usage: simctl create <name> <device type id> [<runtime id>]")
    name, kind = args[0], args[1]
    runtime = args[2] if len(args) > 2 else newest_ios(state)
    if kind not in [one["identifier"] for one in state["devicetypes"]]:
        fail(f"Invalid device type: {kind}", 161)
    installed = [one["identifier"] for one in state["runtimes"] if one.get("isAvailable", True)]
    if runtime not in installed:
        fail(f"Invalid runtime: {runtime}", 162)
    udid = str(uuid.uuid4()).upper()
    state["devices"].setdefault(runtime, []).append(
        {"udid": udid, "name": name, "state": "Shutdown", "deviceTypeIdentifier": kind, "isAvailable": True}
    )
    print(udid)


def refused_boot(device):
    if not device.get("isAvailable", True):
        fail("Unable to boot device because we cannot determine the runtime bundle.", 149)
    if (HERE / "boot-fails").exists():
        fail("Unable to boot device in current state: Shutdown", 149)
    if device["state"] != "Shutdown":
        fail(f"Unable to boot device in current state: {device['state']}", 149)


def bootstatus(args):
    """`simctl bootstatus <udid> -b`, which takes the lock only while it reads or writes."""
    with held() as state:
        device = found(state, args)
        if device["state"] == "Booted":
            print("Device already booted, nothing to do.")
            return
        refused_boot(device)
    # What `simctl` finds and what it asks for are apart: another may boot it in between.
    time.sleep(seconds_in("slow-boot", 0))
    with held() as state:
        device = found(state, args)
        refused_boot(device)
        passing(device, "Booting", seconds_in("boot-takes", 0.2), "Booted")
        save(state)
    gives_up = time.time() + WAITS_AT_MOST
    while time.time() < gives_up:
        time.sleep(0.05)
        with held() as state:
            if found(state, args)["state"] == "Booted":
                print("Device booted.")
                return
    fail("Timed out waiting for the device to boot", 1)


def boot(state, args):
    """A plain `simctl boot`, as a tool such as `xcodebuild` runs it: booted at once."""
    device = found(state, args)
    refused_boot(device)
    passing(device, "Booted", 0, "Booted")


def shutdown(state, args):
    device = found(state, args)
    if device["state"] not in ("Booted", "Booting"):
        fail(f"Unable to shutdown device in current state: {device['state']}", 149)
    passing(device, "Shutting Down", seconds_in("slow-shutdown", 0), "Shutdown")


def delete(state, args):
    device = found(state, args)
    runtime, _ = find(state, device["udid"])
    state["devices"][runtime].remove(device)


def main():
    args = sys.argv[1:]
    with open(HERE / "xcrun-calls", "a") as calls:
        calls.write(json.dumps(args) + "\n")
    if (HERE / "no-simctl").exists():
        fail('xcrun: error: unable to find utility "simctl", not a developer tool or in PATH', 72)
    if not args or args[0] != "simctl" or len(args) < 2:
        fail("xcrun: error: no such tool", 72)
    command, rest = args[1], args[2:]
    if command == "list" and (HERE / "list-fails").exists():
        fail("An error was encountered processing the command (domain=NSPOSIXErrorDomain, code=60)", 60)
    if command == "bootstatus":
        bootstatus(rest)
        return
    handlers = {"create": create, "boot": boot, "shutdown": shutdown, "delete": delete}
    with held() as state:
        if command == "list":
            listed(state, rest)
            return
        if command not in handlers:
            fail(f"Unknown subcommand '{command}'")
        handlers[command](state, rest)
        save(state)


main()
