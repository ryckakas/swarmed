#!/usr/bin/env python3
"""A stand-in `open` for the device tests: it writes what it was asked to open into
`open-calls` beside it, one JSON list each, and opens nothing.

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
if args and args[0].startswith("devices://") and (HERE / "no-device-hub").exists():
    print(f"No application knows how to open URL {args[0]}", file=sys.stderr)
    sys.exit(1)
