#!/usr/bin/env python3
"""Check the title-only print invocation and return a Claude Code result envelope."""
import json
import os
import sys

if marker := os.environ.get("NAMING_FIXTURE_CLAUDE_CALL"):
    with open(marker, "w") as called:
        called.write("called")
    sys.exit(1)

args = sys.argv
def option(name):
    return args[args.index(name) + 1]

assert os.listdir() == []
assert not any(name.startswith("SWARMED_") for name in os.environ)
assert option("--tools") == ""
assert option("--setting-sources") == "user"
assert option("--output-format") == "stream-json" and "--verbose" in args
assert "--disable-slash-commands" in args and "--no-session-persistence" in args
assert "--strict-mcp-config" in args and "--safe-mode" in args
assert "Never answer the request itself" in option("--system-prompt")
assert sys.stdin.read() == "/deploy production"
model = option("--model") if "--model" in args else "CLI default"
settings = json.loads(option("--settings"))
assert settings["disableAllHooks"] and settings["fallbackModel"] == []
assert not set(settings) - {"model", "fallbackModel", "disableAllHooks"}
assert "UNRELATED" not in os.environ
if "--model" not in args:
    model = settings.get("model", model)
if model != "missing-init":
    print(json.dumps({"type": "system", "subtype": "init", "model": model,
                      "tools": ["Bash"] if model == "tools-offered" else []}))
if model == "switched-model":
    print(json.dumps({"type": "system", "subtype": "model_fallback", "fallback_model": "other"}))
if model == "broken-json":
    print('{"result":"partial"')
    sys.exit(0)
used = "other" if model == "mismatched-model" else model
if model != "missing-answer":
    print(json.dumps({"type": "assistant", "message": {"model": used, "content": []}}))
if model == "check-account":
    assert os.environ["ANTHROPIC_API_KEY"] == "fixture"
    assert os.environ["NAMING_FIXTURE_TASK"] == "used"
    model = "Claude fixture account"
print(json.dumps({"type": "result", "subtype": "success", "is_error": model == "quota",
                  "stop_reason": "max_tokens" if model == "wrong-stop" else "end_turn",
                  "result": "  " if model == "blank" else model}))
if model == "bad-exit":
    sys.exit(1)
