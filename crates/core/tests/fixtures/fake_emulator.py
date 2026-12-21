#!/usr/bin/env python3
"""A stand-in Android emulator for the device tests, installed as `<sdk>/emulator/emulator`.

`-list-avds` lists the AVDs in `ANDROID_AVD_HOME`, after a line of its own as the emulator
prints. `-avd <name> -port <port>` runs the AVD `<name>.ini` in `ANDROID_AVD_HOME` names,
refusing one there is not: it listens on the port and the one after it as the emulator does,
writes what it was started with into `<sdk>/fake-state/started`, one JSON line each, and what
`adb` reads of it into `<sdk>/fake-state/emulator-<port>`. It counts as booted a moment after.

It ends when told to (by `adb emu kill`, which takes that file away, or a signal), and in any
case once its SDK's folder is gone or after two minutes: a test that fails leaves no stand-in
running. A file `<sdk>/fake-emulator-fails` has it end at once, saying why.
"""

import json
import os
import signal
import socket
import sys
import time
from pathlib import Path

SDK = Path(__file__).resolve().parent.parent
STATE = SDK / "fake-state"
LIFETIME = 120


def avds(home):
    print("INFO    | Storing crashdata in: /tmp/android-x/emu-crash-36.db")
    for ini in sorted(home.glob("*.ini")):
        print(ini.stem)


def config_of(ini):
    values = dict(line.split("=", 1) for line in ini.read_text().splitlines() if "=" in line)
    return Path(values.get("path", "")) / "config.ini"


def listen(port):
    held = []
    for one in (port, port + 1):
        try:
            sock = socket.socket()
            sock.bind(("127.0.0.1", one))
            sock.listen()
            held.append(sock)
        except OSError:
            pass
    return held


def main():
    args = sys.argv[1:]
    home = Path(os.environ.get("ANDROID_AVD_HOME", ""))
    if args == ["-list-avds"]:
        avds(home)
        return
    avd = args[args.index("-avd") + 1]
    port = int(args[args.index("-port") + 1])
    ini = home / f"{avd}.ini"
    if not ini.exists():
        print(f"PANIC: Unknown AVD name [{avd}], use -list-avds to see valid list.")
        sys.exit(1)
    if not config_of(ini).exists():
        print(f"PANIC: Missing config.ini for AVD [{avd}]")
        sys.exit(1)
    if (SDK / "fake-emulator-fails").exists():
        print("ERROR   | Not enough space to create userdata partition.")
        sys.exit(1)
    STATE.mkdir(exist_ok=True)
    started = {
        "avd": avd,
        "port": port,
        "avd_home": str(home),
        "android_home": os.environ.get("ANDROID_HOME"),
        "pid": os.getpid(),
    }
    with open(STATE / "started", "a") as log:
        log.write(json.dumps(started) + "\n")
    held = listen(port)
    serial = STATE / f"emulator-{port}"
    serial.write_text(json.dumps({"pid": os.getpid(), "avd": avd, "booted_at": time.time() + 0.3}))
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
    until = time.time() + LIFETIME
    try:
        while SDK.exists() and serial.exists() and time.time() < until:
            time.sleep(0.1)
    finally:
        serial.unlink(missing_ok=True)
        for sock in held:
            sock.close()


main()
