#!/usr/bin/env python3
"""A stand-in `adb` for the device tests, installed as `<sdk>/platform-tools/adb`. It answers as
adb 1.0.41 was seen to (#716), for `-s emulator-<port>`:

- `emu <command>`: sent to the console on `<port>`, whatever listens there, as adb does; what it
  answers is printed. Nothing listening fails.
- `shell getprop sys.boot_completed`, of a stand-in emulator (`fake_emulator.py`) its SDK
  knows by `fake-state/emulator-<port>`, which one writes once it holds both its ports: "device
  not found" without one, then "device offline", both failing; then an empty line, then `1`
  once it has booted.
- `shell` with a write to `/sdcard`: refused until its storage takes writes, a moment after
  it booted, as on a cold boot.

Anything else fails as `adb` does. Each call is written into `<sdk>/fake-state/adb-calls`, one
JSON list each.
"""

import json
import socket
import sys
import time
from pathlib import Path

SDK = Path(__file__).resolve().parent.parent
STATE = SDK / "fake-state"


def fail(said):
    print(said, file=sys.stderr)
    sys.exit(1)


def emu(port, words):
    try:
        conn = socket.create_connection(("127.0.0.1", port), timeout=5)
    except OSError as error:
        fail(f"error: could not connect to TCP port {port}: {error.strerror}")
    with conn:
        conn.sendall((" ".join(words) + "\n").encode())
        answer = b""
        while chunk := conn.recv(4096):
            answer += chunk
    sys.stdout.write(answer.decode().replace("\r\n", "\n"))


def shell(serial, words):
    known = STATE / serial
    if not known.exists():
        fail(f"adb: device '{serial}' not found")
    emulator = json.loads(known.read_text())
    now = time.time()
    if now < emulator["online_at"]:
        fail("adb: device offline")
    if words == ["getprop", "sys.boot_completed"]:
        print("1" if now >= emulator["booted_at"] else "")
    elif "/sdcard" in " ".join(words):
        if now < emulator["storage_at"]:
            fail("touch: '/sdcard/Download/.swarmed': Operation not permitted")
    else:
        fail(f"/system/bin/sh: {words[0]}: inaccessible or not found")


def main():
    args = sys.argv[1:]
    STATE.mkdir(exist_ok=True)
    with open(STATE / "adb-calls", "a") as calls:
        calls.write(json.dumps(args) + "\n")
    if len(args) < 3 or args[0] != "-s" or not args[1].startswith("emulator-"):
        fail("adb: usage unknown")
    serial, rest = args[1], args[2:]
    if rest[0] == "emu":
        emu(int(serial.removeprefix("emulator-")), rest[1:])
    elif rest[0] == "shell":
        shell(serial, rest[1:])
    else:
        fail(f"adb: unknown command {rest[0]}")


main()
