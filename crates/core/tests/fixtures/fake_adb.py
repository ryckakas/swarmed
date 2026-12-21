#!/usr/bin/env python3
"""A stand-in `adb` for the device tests, installed as `<sdk>/platform-tools/adb`.

It knows the stand-in emulators of its SDK (`fake_emulator.py`) by what they write into
`<sdk>/fake-state/emulator-<port>`, and answers, for `-s emulator-<port>`:

- `shell getprop sys.boot_completed`: `1` once the emulator has booted, an empty line before;
- `emu kill`: the emulator ends.

Anything else, or an emulator there is not, fails as `adb` does. Each call is written into
`<sdk>/fake-state/adb-calls`, one JSON list each.
"""

import json
import os
import signal
import sys
import time
from pathlib import Path

SDK = Path(__file__).resolve().parent.parent
STATE = SDK / "fake-state"

args = sys.argv[1:]
STATE.mkdir(exist_ok=True)
with open(STATE / "adb-calls", "a") as calls:
    calls.write(json.dumps(args) + "\n")
if len(args) < 3 or args[0] != "-s":
    print("adb: usage unknown", file=sys.stderr)
    sys.exit(1)
serial, rest = args[1], args[2:]
known = STATE / serial
if not known.exists():
    print(f"adb: device '{serial}' not found", file=sys.stderr)
    sys.exit(1)
emulator = json.loads(known.read_text())
if rest == ["shell", "getprop", "sys.boot_completed"]:
    print("1" if time.time() >= emulator["booted_at"] else "")
elif rest == ["emu", "kill"]:
    print("OK: killing emulator, bye bye")
    known.unlink(missing_ok=True)
    try:
        os.kill(emulator["pid"], signal.SIGTERM)
    except ProcessLookupError:
        pass
else:
    print(f"adb: unknown command {rest}", file=sys.stderr)
    sys.exit(1)
