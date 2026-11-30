"""ACP discovery and the Codex app-server JSON-RPC protocol. No real credentials or network."""
import json
import os
import subprocess
import sys
import time
from pathlib import Path

scenario = sys.argv[1]
native = sys.argv[2:4] == ["cli", "app-server"]
if native and scenario in ("adapter-settings", "rerouted-provider"):
    assert sys.argv[4:] == ["-c", 'model_provider="configured-provider"']
assert os.environ["NAMING_FIXTURE_ACCOUNT"] == "configured"
assert os.listdir() == []
assert not any(name.startswith("SWARMED_") for name in os.environ)
if scenario == "check-account":
    assert os.environ["NAMING_FIXTURE_PROVIDER"] == "stored"

def send(message):
    print(json.dumps(message), flush=True)

def event(method, **params):
    send({"method": method, "params": params})

def check_prompt(params):
    assert params["threadId"] == "namer" and params["environments"] == []
    text = params["input"][0]["text"]
    assert not text.startswith("/") and '"/deploy production"' in text
    assert params["outputSchema"]["required"] == ["title"]

def respond(request, result):
    send({"id": request["id"], "result": result})

model = "ACP native model"
for line in sys.stdin:
    request = json.loads(line)
    method, params = request["method"], request.get("params", {})
    if not native:
        if record := os.environ.get("NAMING_FIXTURE_TRACE"):
            with open(record, "a") as trace:
                trace.write(method + "\n")
        assert method == "initialize"  # A regular ACP session could run tools and persist history.
        assert not any(params["clientCapabilities"].values())
        name = "legacy-ACP" if scenario == "unknown-adapter" else "@agentclientprotocol/codex-acp"
        respond(request, {"protocolVersion": 1, "agentInfo": {"name": name}, "agentCapabilities": {}})
    elif method == "initialize":
        assert params["capabilities"]["experimentalApi"]
        respond(request, {"userAgent": "swarmed/next" if scenario == "unknown-engine" else "swarmed/0.166.0"})
    elif method == "initialized":
        continue
    elif method == "config/read":
        local = not os.path.samefile(params["cwd"], os.getcwd())
        config = {"mcp_servers": {"global-server": {"command": "never-start"}}}
        if local:
            assert params["cwd"] == os.environ["NAMING_FIXTURE_PROJECT"]
            config["model"] = "project model"
            if scenario == "different-provider":
                config["model_provider"] = "other account"
        respond(request, {"config": config})
    elif method == "experimentalFeature/list":
        names = ["shell_tool", "apply_patch_freeform", "js_repl", "hooks", "plugins", "apps", "image_generation", "view_image", "goals"]
        initial = params["threadId"] is None
        respond(request, {"data": [{"name": name, "stage": "stable", "enabled":
                                    initial or (scenario == "tools-enabled" and name == "shell_tool")}
                                   for name in names]})
    elif method == "thread/start":
        assert os.path.samefile(params["cwd"], os.getcwd())
        assert params["ephemeral"] and not params["allowProviderModelFallback"]
        assert params["environments"] == params["runtimeWorkspaceRoots"] == params["selectedCapabilityRoots"] == []
        assert params["approvalPolicy"] == "never" and params["sandbox"] == "read-only"
        assert "Never answer the request itself" in params["baseInstructions"]
        config = params["config"]
        assert config["mcp_servers.global-server.enabled"] is False
        for feature in ("shell_tool", "apply_patch_freeform", "js_repl", "hooks", "plugins", "apps", "image_generation", "view_image", "goals"):
            assert config["features." + feature] is False
        assert config["web_search"] == "disabled" and config["notify"] == []
        assert not config["tools.experimental_request_user_input.enabled"]
        if scenario == "adapter-settings":
            assert params["modelProvider"] == "configured-provider" and config["model"] == "adapter model"
            assert config["model_providers"]["configured-provider"]["name"] == "Fixture"
        model = params.get("model", model)
        if scenario in ("unsupported", "auth"):
            send({"id": request["id"], "error": {"code": -1, "message": scenario}})
            continue
        if scenario == "ignored":
            model = "different"
        thread = {"id": "namer", "ephemeral": scenario != "history", "path": None,
                  "environments": ["local"] if scenario == "workspace" else [], "cliVersion": "0.166.0"}
        respond(request, {"thread": thread, "runtimeWorkspaceRoots": [], "model": model,
                          "approvalPolicy": "never", "sandbox": {"type": "readOnly", "networkAccess": False},
                          "modelProvider": "other" if scenario == "rerouted-provider" else params.get("modelProvider"),
                          "reasoningEffort": config.get("model_reasoning_effort")})
    elif method == "mcpServerStatus/list":
        assert params["threadId"] == "namer"
        respond(request, {"data": [{"name": "global-server", "runtimeStatus":
                                    "ready" if scenario == "global-mcp" else "disabled", "tools": {}}]})
    elif method == "turn/start":
        check_prompt(params)
        if record := os.environ.get("NAMING_FIXTURE_TRACE"):
            with open(record, "a") as trace:
                trace.write(method + "\n")
        turn = {"id": "turn", "status": "inProgress", "items": []}
        if scenario == "early-start":
            event("turn/started", threadId="namer", turn=turn)
        respond(request, {"turn": turn})
        if scenario != "early-start":
            event("turn/started", threadId="namer", turn=turn)
        if scenario == "wait":
            started = Path(os.environ["NAMING_FIXTURE_STARTED"])
            subprocess.Popen([sys.executable, "-c",
                "import sys,time; from pathlib import Path; time.sleep(.4); Path(sys.argv[1]).touch()",
                str(started.with_name("leftover"))])
            started.write_text(os.getcwd())
            time.sleep(30)
        if scenario == "rerouted":
            event("model/rerouted", threadId="namer", turnId="turn", fromModel=model, toModel="other")
        if scenario == "tool":
            event("item/started", threadId="namer", turnId="turn",
                  item={"type": "commandExecution", "id": "tool"})
        if scenario == "permissions":
            send({"id": 923, "method": "item/commandExecution/requestApproval", "params": {}})
        answer = json.dumps({"title": "" if scenario == "blank" else model})
        if scenario in ("early-start", "late-start"):
            for phase in ("commentary", "partial_answer"):
                event("item/completed", threadId="namer", turnId="turn",
                      item={"id": phase, "type": "agentMessage", "phase": phase, "text": "Drafting"})
        event("item/agentMessage/delta", threadId="namer", turnId="turn", delta="partial")
        if scenario != "partial":
            event("item/completed", threadId="namer", turnId="turn",
                  item={"id": "answer", "type": "agentMessage", "text": answer,
                        "phase": "partial_answer" if scenario == "only-partial-phase" else "final_answer"})
        if scenario == "disconnected":
            sys.exit(0)
        event("turn/completed", threadId="namer", turn={"id": "turn", "items": [],
              "status": "failed" if scenario == "limit" else "completed"})
    else:
        raise ValueError(method)
