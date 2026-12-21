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
  on the newest iOS;
- `simctl bootstatus <udid> -b`, booting it, and `simctl shutdown <udid>` and
  `simctl delete <udid>`, refusing as `simctl` does where it would.

A file `no-simctl` beside it has it answer as `xcrun` does on a Mac without Xcode, and
`boot-fails` has every boot fail, `list-fails` every `simctl list`, and `slow-boot` has a boot
wait the seconds it holds before it starts, with the simulator still shut down and other calls
answered meanwhile.
"""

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


def find(state, udid):
    for runtime, devices in state["devices"].items():
        for device in devices:
            if device["udid"] == udid:
                return runtime, device
    return None, None


SECTIONS = ["devices", "devicetypes", "runtimes", "pairs"]
USAGE = "Usage: simctl list [-j | --json] [-v] [devices|devicetypes|runtimes|pairs] [<search term>|available]"


def matches(item, term):
    if term == "available":
        return item.get("isAvailable", True)
    return any(term.lower() in str(item.get(key, "")).lower() for key in ("name", "udid"))


def section_of(state, section, term):
    value = state.get(section, {} if section in ("devices", "pairs") else [])
    if term is None:
        return value
    if section == "devices":
        return {runtime: [one for one in devices if matches(one, term)] for runtime, devices in value.items()}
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


def create(state, args):
    if len(args) < 2:
        fail("Usage: simctl create <name> <device type id> [<runtime id>]")
    name, kind = args[0], args[1]
    runtime = args[2] if len(args) > 2 else IOS_27
    if kind not in [one["identifier"] for one in state["devicetypes"]]:
        fail(f"Invalid device type: {kind}", 161)
    if runtime not in state["devices"]:
        fail(f"Invalid runtime: {runtime}", 162)
    udid = str(uuid.uuid4()).upper()
    state["devices"][runtime].append(
        {"udid": udid, "name": name, "state": "Shutdown", "deviceTypeIdentifier": kind, "isAvailable": True}
    )
    print(udid)


def bootstatus(state, args):
    _, device = find(state, args[0] if args else "")
    if device is None:
        fail(f"Invalid device: {args[0] if args else ''}", 148)
    if (HERE / "boot-fails").exists():
        fail("Unable to boot device in current state: Shutdown", 149)
    if device["state"] == "Booted":
        print("Device already booted, nothing to do.")
    else:
        time.sleep(0.2)
        device["state"] = "Booted"
        print("Device booted.")


def shutdown(state, args):
    _, device = find(state, args[0] if args else "")
    if device is None:
        fail(f"Invalid device: {args[0] if args else ''}", 148)
    if device["state"] != "Booted":
        fail(f"Unable to shutdown device in current state: {device['state']}", 149)
    device["state"] = "Shutdown"


def delete(state, args):
    runtime, device = find(state, args[0] if args else "")
    if device is None:
        fail(f"Invalid device: {args[0] if args else ''}", 148)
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
    if command == "bootstatus" and (HERE / "slow-boot").exists():
        time.sleep(float((HERE / "slow-boot").read_text()))
    with open(LOCK, "w") as held:
        fcntl.flock(held, fcntl.LOCK_EX)
        state = json.loads(STATE.read_text()) if STATE.exists() else FIRST
        if command == "list":
            listed(state, rest)
            return
        handlers = {"create": create, "bootstatus": bootstatus, "shutdown": shutdown, "delete": delete}
        if command not in handlers:
            fail(f"Unknown subcommand '{command}'")
        handlers[command](state, rest)
        STATE.write_text(json.dumps(state))


main()
