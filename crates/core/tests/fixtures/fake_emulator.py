#!/usr/bin/env python3
"""A stand-in Android emulator for the device tests, installed as `<sdk>/emulator/emulator`. It
behaves as emulator 37.3 was seen to (#716):

- `-list-avds` lists the AVDs in `ANDROID_AVD_HOME` by name, one a line, and nothing else.
- `-avd <name> -port <port>` runs the AVD `<name>.ini` there names, refusing one there is not.
  What it was started with goes into `<sdk>/fake-state/started`, one JSON line each.
  - Its console listens on the port, and adb's port is the next one. If either is taken, or
    listed in `<sdk>/fake-state/taken-ports` (as if taken between Swarmed's look and the
    start), it binds neither, says nothing and runs on unseen, as the emulator does: only its
    process can end it.
  - While `<sdk>/fake-state/beaten-starts` holds a number above 0, each start takes one off
    it and is beaten to its ports by another emulator, as one starting at the same moment on
    other data would: that other one (`--another <port>`, its process in
    `fake-state/another-<port>`) holds them and answers `avd path` with another AVD's folder,
    and this one runs on unseen.
  - Its console answers what `adb emu` sends it (`fake_adb.py`): `avd path` with its AVD's
    folder then `OK`, `kill` with `OK: killing emulator, bye bye` then `OK`, closing a moment
    later. One that connects and leaves without a word is let go.
  - What adb reads of it goes into `<sdk>/fake-state/emulator-<port>`: it is offline at
    first, then boots, and its storage takes writes a moment after that.
  - The first one starts the `netsimd` all of them share, as the emulator does, in its own
    process group; that one ends by itself once no emulator is left (`--netsimd`).
  - Without `-no-snapshot` it loads the quick-boot snapshot in its AVD's folder
    (`snapshots/default_boot`), saying so in `started`, and saves one as it closes.
  - `-no-window`, `-grpc <port>` and `-grpc-use-token` are taken, and recorded in `started`
    as every argument is. With `-grpc`, once its console listens, it writes its discovery file
    `<sdk>/fake-state/running/pid_<pid>.ini`, as the emulator writes it in its discovery
    folder (the test points the core there, `Core::set_android_discovery_dir`): its ports, its
    AVD, `grpc.token` and last `grpc.port`. It removes the file as it closes; a SIGKILL leaves
    it, as the emulator's. It does not listen on its gRPC port: a test that needs a gRPC
    there serves one of its own, and names it.
    - `grpc.port` is its `-grpc` port, or the one `<sdk>/fake-state/grpc-port` names (a
      test's own gRPC server).
    - `grpc.token` is a made-up one, or the one `<sdk>/fake-state/grpc-token` holds.
    - While `<sdk>/fake-state/grpc-on-ipv6` holds a number above 0, each start takes one off
      it and listens on its gRPC port of `[::1]`, still naming it, as the emulator does when
      something else holds the port on `127.0.0.1`.
    - While `<sdk>/fake-state/grpc-failed` holds a number above 0, each start takes one off it
      and writes no discovery file, as the emulator does when the port is held on both
      loopback addresses (which then hangs and ends by itself; this one runs on).
    - With `<sdk>/fake-state/discovery-left` there as it closes, it leaves its discovery file,
      as an emulator ended by a SIGKILL does, without a test having to wait for one.
- A SIGTERM closes it as `kill` does.

It ends in any case once its SDK's folder is gone or after two minutes: a test that fails
leaves no stand-in running. A file `<sdk>/fake-emulator-fails` has it end at once, saying why.
"""

import fcntl
import json
import os
import signal
import socket
import subprocess
import sys
import threading
import time
from pathlib import Path

SDK = Path(__file__).resolve().parent.parent
STATE = SDK / "fake-state"
LIFETIME = 120
RUNNING = STATE / "running"
# A made-up token: the emulator writes 86 base64 characters of its own there.
TOKEN = "made-up-token-of-the-stand-in-emulator"
# How long it takes to close once asked; and from its start, until adb sees it online, until
# it has booted, and until its storage takes writes.
CLOSING = 0.5
ONLINE = 0.1
BOOTED = 0.3
STORAGE = 0.6


def values(ini):
    lines = ini.read_text().splitlines()
    return dict(line.split("=", 1) for line in lines if "=" in line)


def avds(home):
    for ini in sorted(home.glob("*.ini")):
        print(ini.stem)


def taken():
    listed = STATE / "taken-ports"
    if not listed.exists():
        return set()
    return {int(port) for port in listed.read_text().split()}


def bind(port):
    """Both ports, or neither if either is taken."""
    if port in taken() or port + 1 in taken():
        return None
    held = []
    for one in (port, port + 1):
        sock = socket.socket()
        # As qemu does: what an earlier one's connections left waiting does not keep it off
        # the port; one that listens there does.
        sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        try:
            sock.bind(("127.0.0.1", one))
        except OSError:
            sock.close()
            for other in held:
                other.close()
            return None
        sock.listen()
        held.append(sock)
    return held


def command_of(conn):
    said = b""
    while not said.endswith(b"\n"):
        chunk = conn.recv(1024)
        if not chunk:
            break
        said += chunk
    return said.decode().strip()


def serve(console, folder, closing):
    while True:
        try:
            conn, _ = console.accept()
        except OSError:
            return
        with conn:
            try:
                answer(conn, folder, closing)
            except OSError:
                # One that connected and left at once, as Swarmed does to see whether anything
                # listens on a port, takes no answer: the console goes on.
                pass


def answer(conn, folder, closing):
    command = command_of(conn)
    if command == "avd path":
        conn.sendall(f"{folder}\r\nOK\r\n".encode())
    elif command == "kill":
        conn.sendall(b"OK: killing emulator, bye bye\r\nOK\r\n")
        closing.set()
    else:
        conn.sendall(b"KO: unknown command\r\n")


def beaten():
    """Whether this start is one another emulator wins, as `beaten-starts` counts them."""
    return counted_down("beaten-starts")


def counted_down(name):
    """Whether `fake-state/<name>` holds a number above 0, which this start then takes one off."""
    counted = STATE / name
    if not counted.exists():
        return False
    with open(counted, "r+") as file:
        fcntl.flock(file, fcntl.LOCK_EX)
        left = int(file.read().strip() or 0)
        if left <= 0:
            return False
        file.seek(0)
        file.truncate()
        file.write(str(left - 1))
    return True


def start_another(port):
    """Another emulator, of other data, on `port`, which it holds until its SDK is gone."""
    other = subprocess.Popen(
        [sys.executable, __file__, "--another", str(port)],
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        start_new_session=True,
    )
    (STATE / f"another-{port}").write_text(str(other.pid))


def another(port):
    held = bind(port)
    if held is None:
        return
    folder = Path("/elsewhere/.android/avd/another.avd")
    threading.Thread(target=serve, args=(held[0], folder, threading.Event()), daemon=True).start()
    until = time.time() + LIFETIME
    while SDK.exists() and time.time() < until:
        time.sleep(0.1)


def flag(name, default):
    """What `fake-state/<name>` holds, or `default` without it."""
    written = STATE / name
    return written.read_text().strip() if written.exists() else default


def discovery(port, folder, avd, args):
    """Writes the discovery file of a start with `-grpc`, as `grpc-*` in the state says: the file
    and what listens on `[::1]`, if anything, which it holds until it ends."""
    if "-grpc" not in args or counted_down("grpc-failed"):
        return None, None
    grpc = int(args[args.index("-grpc") + 1])
    held = None
    if counted_down("grpc-on-ipv6"):
        held = socket.socket(socket.AF_INET6)
        held.setsockopt(socket.IPPROTO_IPV6, socket.IPV6_V6ONLY, 1)
        held.bind(("::1", grpc))
        held.listen()
    named = int(flag("grpc-port", grpc))
    RUNNING.mkdir(parents=True, exist_ok=True)
    written = RUNNING / f"pid_{os.getpid()}.ini"
    lines = [
        "emulator.build=0",
        f"avd.id={avd}",
        "emulator.version=37.3.10.0",
        f"port.serial={port}",
        f"port.adb={port + 1}",
        f"avd.name={avd}",
        f"avd.dir={folder}",
        f"cmdline=\"emulator\" {' '.join(args)}",
        f"grpc.token={flag('grpc-token', TOKEN)}",
        "grpc.allowlist=/sdk/emulator/lib/emulator_access.json",
        f"grpc.port={named}",
    ]
    written.write_text("\n".join(lines) + "\n")
    return written, held


def alive(pid):
    try:
        os.kill(pid, 0)
    except OSError:
        return False
    return True


def share_netsimd():
    """Starts the one netsimd, as the first emulator does, in this one's process group."""
    written = STATE / "netsimd"
    if written.exists() and alive(int(written.read_text())):
        return
    started = subprocess.Popen(
        [sys.executable, __file__, "--netsimd"],
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    written.write_text(str(started.pid))


def netsimd():
    until = time.time() + LIFETIME
    alone_since = None
    while SDK.exists() and time.time() < until:
        if any(STATE.glob("emulator-*")):
            alone_since = None
        elif alone_since is None:
            alone_since = time.time()
        elif time.time() - alone_since > 1:
            return
        time.sleep(0.1)


def run(avd, port, home, args):
    ini = home / f"{avd}.ini"
    if not ini.exists():
        print(f"PANIC: Unknown AVD name [{avd}], use -list-avds to see valid list.")
        sys.exit(1)
    folder = Path(values(ini).get("path", ""))
    if not (folder / "config.ini").exists():
        print(f"PANIC: Missing config.ini for AVD [{avd}]")
        sys.exit(1)
    if (SDK / "fake-emulator-fails").exists():
        print("ERROR   | Not enough space to create userdata partition.")
        sys.exit(1)
    snapshot = folder / "snapshots" / "default_boot"
    quick = "-no-snapshot" not in args
    STATE.mkdir(exist_ok=True)
    started = {
        "avd": avd,
        "port": port,
        "args": args,
        "avd_home": str(home),
        "android_home": os.environ.get("ANDROID_HOME"),
        "pid": os.getpid(),
        "snapshot_loaded": quick and snapshot.exists(),
    }
    with open(STATE / "started", "a") as log:
        log.write(json.dumps(started) + "\n")
    closing = threading.Event()
    signal.signal(signal.SIGTERM, lambda *_: closing.set())
    if beaten():
        start_another(port)
        held = None
    else:
        held = bind(port)
    serial = STATE / f"emulator-{port}"
    found, grpc = None, None
    if held is not None:
        threading.Thread(target=serve, args=(held[0], folder, closing), daemon=True).start()
        now = time.time()
        times = {"online_at": now + ONLINE, "booted_at": now + BOOTED, "storage_at": now + STORAGE}
        serial.write_text(json.dumps({"pid": os.getpid(), "avd": avd, **times}))
        found, grpc = discovery(port, folder, avd, args)
        share_netsimd()
    until = time.time() + LIFETIME
    while SDK.exists() and not closing.is_set() and time.time() < until:
        time.sleep(0.05)
    if closing.is_set():
        time.sleep(CLOSING)
        if quick and held is not None:
            snapshot.mkdir(parents=True, exist_ok=True)
            (snapshot / "ram.bin").write_text("saved")
    if held is not None:
        serial.unlink(missing_ok=True)
        for sock in held:
            sock.close()
    if found is not None and not (STATE / "discovery-left").exists():
        found.unlink(missing_ok=True)
    if grpc is not None:
        grpc.close()


def main():
    args = sys.argv[1:]
    if args == ["--netsimd"]:
        netsimd()
        return
    if args[:1] == ["--another"]:
        another(int(args[1]))
        return
    home = Path(os.environ.get("ANDROID_AVD_HOME", ""))
    if args == ["-list-avds"]:
        avds(home)
        return
    avd = args[args.index("-avd") + 1]
    port = int(args[args.index("-port") + 1])
    run(avd, port, home, args)


main()
