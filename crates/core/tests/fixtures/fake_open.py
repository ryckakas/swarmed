#!/usr/bin/env python3
"""A stand-in `open` for the device tests: it writes what it was asked to open into
`open-calls` beside it, one JSON list each, `-g` (open behind, without bringing the app
forward) among it when asked, and opens nothing.

A file `no-device-hub` beside it has it refuse a `devices://` address, as `open` does where no
app takes it (before Xcode 27).
"""

import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
args = sys.argv[1:]
with open(HERE / "open-calls", "a") as calls:
    calls.write(json.dumps(args) + "\n")
addresses = [arg for arg in args if arg.startswith("devices://")]
if addresses and (HERE / "no-device-hub").exists():
    print(f"No application knows how to open URL {addresses[0]}", file=sys.stderr)
    sys.exit(1)
