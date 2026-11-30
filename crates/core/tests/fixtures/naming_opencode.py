"""OpenCode 2.3.2's ACP discovery and standalone CLI responses."""
import base64
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
from urllib.parse import unquote
import select
import subprocess
import sys
import time

trace = Path(os.environ["NAMING_TRACE"])
scenario = os.environ["NAMING_SCENARIO"]
args = sys.argv[1:]
assert args[:2] == ["--log-level", "warn"]
assert "/deploy production" not in str(args)
assert "SWARMED_SOCKET" not in os.environ
assert os.environ["FIXTURE_PROVIDER"] == "configured"
assert os.environ["FIXTURE_PROJECT_ENV"] == "selected"
assert Path.cwd() != trace.parent
inline = json.loads(os.environ["OPENCODE_CONFIG_CONTENT"])
assert inline["provider"] == {"fixture": {"options": {"route": "selected"}}}


def record(event):
    with trace.open("a") as log:
        log.write(json.dumps(event) + "\n")


if args[2:] == ["acp"]:
    request = json.loads(input())
    assert request["method"] == "initialize"
    assert request["params"] == {"protocolVersion": 1, "clientCapabilities": {}}
    record("initialize")
    print(json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": {
        "protocolVersion": 1, "agentInfo": {"name": "OpenCode", "version": "2.3.2"}
    }}), flush=True)
    sys.exit(0)

global_dir = Path(os.environ["NAMING_GLOBAL"])
if args[2:] == ["debug", "paths", "config"]:
    record("paths")
    print(global_dir)
    sys.exit(0)

servers = inline.get("mcp", {}).get("servers", {})
if args[2:7] == ["api", "--standalone", "GET", "/api/config", "--header"]:
    assert len(args) == 8 and os.environ["OPENCODE_CONFIG_PROJECT_DISABLE"] == "1"
    name, value = args[7].split(":", 1)
    assert name == "x-opencode-directory" and Path(unquote(value)) == global_dir
    project = bool(os.environ.get("OPENCODE_CONFIG"))
    if project:
        shadow = Path(os.environ["OPENCODE_CONFIG"])
        assert shadow.parent != trace.parent and shadow.name == "opencode.json"
        assert json.loads(shadow.read_text()) == {"model": "fixture/project"}
    record("project config" if project else "base config")
    info = {"providers": {"fixture": {"settings": {"route": "selected"}}},
            "mcp": {"servers": {"fixture": {"type": "local", "command": ["would-run"]}}}}
    result = [{"type": "directory", "path": str(global_dir)}, {"type": "document", "info": info}]
    if scenario == "managed plugin":
        result.append({"type": "document", "info": {"plugins": ["fixture-provider"]}})
    if project:
        info = {"model": {"providerID": "fixture", "model": "project"}}
        result.append({"type": "document", "info": info})
    if servers and scenario != "managed mcp":
        result.append({"type": "document", "info": {"mcp": {"servers": servers}}})
    print(json.dumps(result))
    sys.exit(0)

assert args[2:] == ["serve", "--stdio", "--hostname", "127.0.0.1", "--port", "0"]
assert os.environ["OPENCODE_CONFIG_PROJECT_DISABLE"] == "1"
assert servers == {"fixture": {"type": "local", "command": ["false"], "disabled": True}}
password = os.environ["OPENCODE_PASSWORD"]
assert len(password) >= 32 and password not in str(args)
basic = base64.b64encode(("opencode:" + password).encode()).decode()


def curl_pid(port):
    # Inspect the waiting HTTP client's actual argv without logging it or its credentials.
    processes = subprocess.check_output(["/bin/ps", "-axo", "pid=,ppid=,comm="], text=True)
    for line in processes.splitlines():
        pid, parent, program = line.strip().split(None, 2)
        if parent != str(os.getppid()) or Path(program).name != "curl":
            continue
        command = subprocess.check_output(["/bin/ps", "-ww", "-p", pid, "-o", "args="], text=True)
        if f"http://127.0.0.1:{port}/" in command:
            assert all(secret not in command for secret in ("/deploy production", password, basic))
            return int(pid)
    raise AssertionError("missing HTTP client")


class Generate(BaseHTTPRequestHandler):
    def log_message(self, *_args):
        pass

    def do_POST(self):
        assert self.path == "/api/experimental/generate/text"
        assert self.headers["Authorization"] == "Basic " + basic
        assert self.headers["Content-Type"] == "application/json"
        assert not select.select([sys.stdin], [], [], 0)[0], "private server stdin closed early"
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        assert set(body) <= {"model", "prompt"}
        assert json.dumps('/deploy production\n"quoted" \\ path') in body["prompt"]
        assert "Never answer" in body["prompt"]
        record({"generate": body.get("model")})
        if scenario == "wait":
            started = {"cwd": str(Path.cwd()), "server": os.getpid(),
                       "client": curl_pid(self.server.server_port), "port": self.server.server_port}
            (trace.parent / "started").write_text(json.dumps(started))
            time.sleep(60)
        text = {"refusal": "I cannot do that", "incomplete": '{"title":"Part',
                "trailing": '{"title":"First"} and another', "blank": '{"title":" "}',
                "extra": '{"title":"Title","action":"do it"}'}.get(scenario, '{"title":"Release deployment"}')
        self.send_response({"error": 503, "auth": 401, "redirect": 307}.get(scenario, 200))
        if scenario == "redirect":
            self.send_header("Location", "/redirected")
        response = json.dumps({"data": {"text": text}}).encode()
        self.send_header("Content-Length", str(len(response)))
        self.end_headers()
        self.wfile.write(response)


with HTTPServer(("127.0.0.1", 0), Generate) as server:
    local = f"http://127.0.0.1:{server.server_port}"
    ready = {"foreign host": "http://example.invalid:80", "invalid port": "http://127.0.0.1:0",
             "extra path": local + "/ignored"}.get(scenario, local)
    print(json.dumps({"url": ready}), flush=True)
    server.handle_request()
    assert sys.stdin.read() == ""
