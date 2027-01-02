#!/usr/bin/env python3
"""A scripted ACP agent for the tests. It answers a prompt by its text:

- plain text: streams "echo: <text>" in two chunks;
- "run: <command>": reports a tool call, asks permission, then reports the outcome;
- "permission details": asks about interleaved edit, MCP and sparse tool calls;
- "session tool <way>": asks to use Swarmed's `read_session`, or `list_sessions` for "codex
  elicitation", in one of the ways in SESSION_TOOL_ASKS, then reports the outcome as "run:" does;
- "called <word> <name>": reports a call whose `title`, `name` or `kind`, as <word> says, or with
  "all" each of them, is <name>, then asks permission for it and reports the outcome as "run:"
  does. Its kind is `execute` where <word> is another, and it is handed CALLED_WITH;
- "reads <id> as <server>": reports, as Codex does, a call of `read_session` of that server's on
  that session, and works until the turn is cancelled; the call is only reported, never made;
- "slow": works until the turn is cancelled;
- "git: <arguments>": runs git with them in its worktree, with its own variables, and says how
  it ended and what it printed;
- "guidance": says whether Swarmed's guidance came along with the message;
- "fail": answers the prompt with an error;
- "mcp": names the MCP servers it was given; "mcp args" says what each runs;
- "guidance browser": says whether Swarmed's guidance told it of the task's browser;
- "model": names the model it was put on, or "fake/default" if none;
- "settings": names the options it was set, in the order it was set them, since it was last
  asked;
- "make a plan": presents a plan as Cursor does, by `cursor/create_plan`, and waits. Approved,
  it ends its turn, as Cursor does, or with FAKE_ACP_PLAN_BUILDS=1 sets to work on it at once;
  sent back, it says why; cancelled, it says so and waits for the turn to be cancelled;
- "make a plan <how>": the same, changed by the words in <how>: with "unnamed" no call makes the
  plan and its request names none, with "shown" the call it names was shown before, as any other
  is, with "ended" that one has ended too, with "empty" the plan has no text, and with "twice" a
  second request under the same call, for LATER_PLAN, comes while the first waits: it goes on once
  both are answered, by the later answer;
- "plan after": ends its turn, then presents a plan as "make a plan" does, outside any turn;
- "task": starts a sub-agent as Cursor does, which reads a file and hands back what it found;
- "wake": ends its turn, then carries on by itself, as an agent whose timer went off does;
- "linger": ends its turn, then starts a tool and never says another word;
- "spawn": starts a sub-agent the way the protocol has it, as Codex does, which asks
  permission for "run: cat README.md" and hands back what it found;
- "spawn slow": the same, but the sub-agent works until its session is cancelled;
- "delegate": starts a sub-agent the way OpenCode does to a client that asked to hear of
  them, which works on after the turn and wakes the agent when it is done;
- "inline": the same, to a client that did not ask: the sub-agent's updates come on the
  agent's own stream, marked as the sub-agent's;
- "shell": leaves a shell running, as OpenCode does, and wakes when it ends;
- "background": runs a command in the background as Grok Build does, which says when it ends,
  then takes that up by itself and says when it is done, with no usage update;
- "grok subagent": starts a sub-agent in the background as Grok Build 1.0.92 does, after asking
  permission: its call ends at once, then `subagent_spawned` comes, and the sub-agent asks
  permission for a command it then runs in the background. The turn ends; 0.2 s later the
  command ends, the sub-agent says its last words, `subagent_finished` hands back its `output`,
  and Grok takes that up in a turn of its own, which it says is over;
- "printed": runs a command and sends what it printed only in `_meta`, as Codex does;
- "screenshot": calls a browser's screenshot tool, which returns a line of text and a PNG;
- "think": thinks and says by turns, each in pieces: "Which file?", "Reading.", "Found it.",
  "In auth.rs.", with a thought of blank space before the last; then thinks "Checking it.",
  reads auth.rs, and ends its turn on the thought "It holds.";
- "think later": ends its turn, then thinks "The timer went off." and says so by itself, as
  "wake" does;
- "usage": says "hi" and ends with the usage codex-acp reports of a turn on a warm cache;
- "slow usage": works until the turn is cancelled, and ends with the same usage;
- "grok cost <ticks>": says "ok" and answers with its usage under `_meta`, as Grok Build
  1.0.92 does, priced at so many ticks (10^10 to the dollar); "grok cost" alone leaves the
  cost out, as on an OAuth or pool route, and "grok cost partial" says some calls lacked one.

It answers any request it does not know with JSON-RPC's -32601, method not found.

session/load replays a conversation of two turns before it answers, whatever its id: "earlier
question", typed in two pieces, answered with the thought "Looking.", the reply "earlier
answer" and a call of `ls` that printed "README.md", then a running total of $0.25; then "and
then?", answered "replayed history".

Set FAKE_ACP_LOAD_ONLY=1 to offer only session/load, not session/resume.
Set FAKE_ACP_LIST=1 to offer session/list beside the rest. It lists the conversations of the
folder asked about newest first, a page at a time: `acp-1` on the first page once a session was
opened in that folder, then, after `nextCursor`, `acp-old`, titled "earlier work", on the
second. A folder that is not there is refused, as session/new refuses one.
Set FAKE_ACP_NO_HTTP=1 not to take MCP servers over HTTP (`mcpCapabilities.http`).
Set FAKE_ACP_EFFORT=1 to have an effort setting, standing at medium.
Set FAKE_ACP_RESUME_NOTICE=1 to remark, as Codex does, on the model an earlier conversation
was opened with, right after opening it.
Set FAKE_ACP_MODES=a,b to have modes of its own by these names, standing at the first. An
echo then ends by naming the mode it was put into.
Set FAKE_ACP_CURSOR=1 to answer about its options as Cursor does: modes `agent`, `plan` and
`ask`, standing at `agent`, and a model standing at `auto`. To a client that asks for its
parameterized model picker its models have plain names, and each has effort and fast options
of its own, which only the answer to setting it lists; to any other, every pairing of a model
with an effort is a model of its own. It refuses a model it does not list, and every answer to
setting an option lists all of them as they then stand. With FAKE_ACP_FAST_ON=1 the fast mode of
`gpt-5.5` stands on, as Cursor keeps it from an earlier session.
Set FAKE_ACP_MUTE_OPTIONS=a,b never to answer setting the options by these ids.
Set FAKE_ACP_ANSWER=<text> to answer any plain text with that text instead of an echo, with
`{mode}` in it standing for the mode it was put into, and FAKE_ACP_HEARD=<file> to have every
prompt's text added to that file.
Set FAKE_ACP_TOLD=<file> to have every line it is sent added to that file, as it came and in
the order they came.
Set FAKE_ACP_REOPEN_WHEN=<file> to answer session/resume and session/load only once that file is
there, and to read nothing until then.
Set FAKE_ACP_TITLE_COMMAND=1 to title a shell call with the command itself, as some agents do.
Set FAKE_ACP_PERMISSION_INPUT=missing, null or empty to omit the already reported arguments
from the permission request, or context to update only the working directory.
Set FAKE_ACP_STAY=<file> to carry on after its input has closed, adding to that file as long
as it lives.
Set FAKE_ACP_GROK_FOREGROUND=1 to have "grok subagent" run its sub-agent in the foreground, as
Grok Build 1.0.92 does: `subagent_spawned` comes while the call is open, then the sub-agent's
words and `subagent_finished` with `will_wake: false`, then the call ends with what it handed
back, and the turn goes on. No turn of Grok's own follows.
Set FAKE_ACP_GROK_TICKS=<ticks> to price at so many ticks the usage on every `turn_completed`
of "background", which only the turn Grok takes up by itself is priced by.
Set FAKE_ACP_GROK_FINISH_IN_TURN=1 to have the sub-agent of "grok subagent" finish within the
turn that started it, as a quick one did with Grok Build 1.0.92: `subagent_finished` comes
before the turn ends, and Grok's own turn begins at once after it.
Set FAKE_ACP_GROK_ASK_LATE=1 to have the sub-agent of "grok subagent" ask permission 0.2 s after
the turn that started it ended, not within it.
"""
import json
import os
import shlex
import subprocess
import sys
import time

LOAD_ONLY = os.environ.get("FAKE_ACP_LOAD_ONLY") == "1"
LIST = os.environ.get("FAKE_ACP_LIST") == "1"
CURSOR = os.environ.get("FAKE_ACP_CURSOR") == "1"
MUTED = [name for name in os.environ.get("FAKE_ACP_MUTE_OPTIONS", "").split(",") if name]
FAST_ON = "true" if os.environ.get("FAKE_ACP_FAST_ON") == "1" else "false"
MODES = [name for name in os.environ.get("FAKE_ACP_MODES", "").split(",") if name]
if CURSOR and not MODES:
    MODES = ["agent", "plan", "ask"]
MODE = [{"id": "mode", "currentValue": MODES[0],
         "options": [{"value": name} for name in MODES]}] if MODES else []
TITLE_COMMAND = os.environ.get("FAKE_ACP_TITLE_COMMAND") == "1"
ANSWER = os.environ.get("FAKE_ACP_ANSWER")
HEARD = os.environ.get("FAKE_ACP_HEARD")
TOLD = os.environ.get("FAKE_ACP_TOLD")
REOPEN_WHEN = os.environ.get("FAKE_ACP_REOPEN_WHEN")
STAY = os.environ.get("FAKE_ACP_STAY")
# What an agent with an effort of its own says of it when a conversation opens.
EFFORT = [{"id": "reasoning_effort", "currentValue": "medium",
           "options": [{"value": "low"}, {"value": "medium"}, {"value": "high"}]}
          ] if os.environ.get("FAKE_ACP_EFFORT") == "1" else []
state = {"pending_prompt": None, "tool": None, "permission_id": None, "requests": 100,
         "subagents": False, "child_updates": False, "child": None, "picker": False, "set": [],
         "chosen": {}, "cursor_subagents": False, "plan_ids": [], "grok": None, "opened": None}


def levels(*names):
    return [{"value": name} for name in names]


# The options each of Cursor's models has under its parameterized picker, as Cursor 2026.11.22
# names them: the id of its effort differs from model to model, and only some have fast.
CURSOR_MODELS = {
    "auto": [],
    "gpt-5.5": [
        {"id": "reasoning", "category": "thought_level", "currentValue": "medium",
         "options": levels("none", "low", "medium", "high", "extra-high")},
        {"id": "fast", "currentValue": FAST_ON, "options": levels("false", "true")},
    ],
    "sonnet-4.6": [
        {"id": "effort", "category": "thought_level", "currentValue": "high",
         "options": levels("low", "medium", "high", "max")},
    ],
}
CHILD = "acp-1:subagent:T1"
# As codex-acp says it of a turn on a warm cache: the input leaves out what was read from the
# cache, the output holds the reasoning, and the total adds up all but the thoughts.
WARM_USAGE = {"totalTokens": 24275, "inputTokens": 199, "cachedReadTokens": 24064,
              "cachedWriteTokens": 0, "outputTokens": 12, "thoughtTokens": 7}


def cursor_models():
    """The models Cursor lists: by plain names under its parameterized picker, else each with
    its effort in its name."""
    if state["picker"]:
        return list(CURSOR_MODELS)
    return ["auto", "gpt-5.5-medium", "gpt-5.5-high", "sonnet-4.6-high"]


def cursor_options():
    """Cursor's options as they stand: its mode, its model, and what that model has."""
    model = state.get("model", "auto")
    chosen = state["chosen"].get(model, {})
    params = CURSOR_MODELS.get(model, []) if state["picker"] else []
    params = [{**option, "currentValue": chosen.get(option["id"], option["currentValue"])}
              for option in params]
    return [{"id": "mode", "category": "mode", "currentValue": state.get("mode", MODES[0]),
             "options": levels(*MODES)},
            {"id": "model", "category": "model", "currentValue": model,
             "options": levels(*cursor_models())}] + params


def set_option(request_id, params):
    option, value = params.get("configId"), params.get("value")
    if option in MUTED:
        return
    if CURSOR and option == "model" and value not in cursor_models():
        return send({"id": request_id, "error": {"code": -32602, "message": "no such model: " + value}})
    state["set"].append("%s=%s" % (option, value))
    if option in ("mode", "model"):
        state[option] = value
    elif CURSOR:
        state["chosen"].setdefault(state.get("model", "auto"), {})[option] = value
    send({"id": request_id, "result": {"configOptions": cursor_options()} if CURSOR else {}})


PLAN_CALL = "call-plan"
PLAN = "# Add a README\n\n1. Write README.md.\n"
LATER_PLAN = PLAN + "2. Link to it.\n"


def make_plan(session, how=()):
    """A plan as Cursor presents one: its call, the plan as a list, then the request it waits on.
    The words in `how` change that, as said at the top."""
    plan = "" if "empty" in how else PLAN
    state["session"] = session
    state["plan_call"] = None if "unnamed" in how else PLAN_CALL
    if "shown" in how or "ended" in how:
        update(session, {"sessionUpdate": "tool_call", "toolCallId": PLAN_CALL, "title": "Think it over",
                         "kind": "other", "status": "pending", "rawInput": {"about": "README.md"}})
        if "ended" in how:
            plan_call_update({"status": "completed"})
    elif "unnamed" not in how:
        update(session, {"sessionUpdate": "tool_call", "toolCallId": PLAN_CALL, "title": "Create Plan",
                         "kind": "other", "status": "pending", "rawInput": {"_toolName": "createPlan"}})
        update(session, {"sessionUpdate": "tool_call_update", "toolCallId": PLAN_CALL,
                         "title": "Create Plan: Add a README",
                         "rawInput": {"_toolName": "createPlan", "name": "Add a README", "plan": plan}})
    update(session, {"sessionUpdate": "plan", "entries": [
        {"content": "Write README.md", "priority": "medium", "status": "pending"}]})
    ask_about_plan(plan)
    if "twice" in how:
        ask_about_plan(LATER_PLAN)


def ask_about_plan(plan):
    state["requests"] += 1
    state["plan_ids"].append(state["requests"])
    named = {"toolCallId": state["plan_call"]} if state["plan_call"] else {}
    send({"id": state["requests"], "method": "cursor/create_plan", "params": {
        **named, "name": "Add a README", "overview": "Give the repository a README.",
        "plan": plan, "todos": [{"id": "write", "content": "Write README.md", "status": "pending"}],
        "isProject": False, "phases": []}})


def plan_call_update(more):
    """An update of the call that made the plan, if one did."""
    if state["plan_call"]:
        update(state["session"], {"sessionUpdate": "tool_call_update", "toolCallId": state["plan_call"],
                                  **more})


def plan_answered(result):
    session = state["session"]
    outcome = result["outcome"]
    if outcome["outcome"] == "cancelled":
        # The turn's own cancellation follows, which ends it.
        chunk(session, "plan: cancelled")
        return
    if state["plan_ids"]:
        # The later request still waits, and its answer is the one that counts.
        return
    if outcome["outcome"] == "rejected":
        plan_call_update({"status": "failed"})
        chunk(session, "plan rejected: " + outcome.get("reason", "(no reason)"))
        return finish()
    plan_call_update({"status": "in_progress", "content": [{"type": "content", "content": {
        "type": "text", "text": "Plan saved to file:///plans/readme.plan.md"}}]})
    plan_call_update({"status": "completed"})
    if os.environ.get("FAKE_ACP_PLAN_BUILDS") == "1":
        update(session, {"sessionUpdate": "tool_call", "toolCallId": "call-write", "title": "Edit README.md",
                         "kind": "edit", "status": "completed", "rawInput": {"path": "README.md"}})
        chunk(session, "built it")
    else:
        chunk(session, "The plan is saved.")
    finish()


TASK_CALL = "call-task"
CURSOR_CHILD = "d3fd6dd0"


def cursor_task(session):
    """A sub-agent as Cursor 2026.11.22 tells of one, to a client that asked in `_meta`."""
    if not state["cursor_subagents"]:
        chunk(session, "You did not ask to hear of sub-agents.")
        return finish()
    meta = {"cursor": {"toolCallId": TASK_CALL, "agentId": CURSOR_CHILD, "model": "gpt-5.5-medium"}}
    update(session, {"sessionUpdate": "tool_call", "toolCallId": TASK_CALL, "title": "Task: Read the notes",
                     "kind": "other", "status": "pending",
                     "rawInput": {"_toolName": "task", "prompt": "Read notes.txt.", "description": "Read the notes"}})
    update(session, {"sessionUpdate": "tool_call_update", "toolCallId": TASK_CALL, "status": "in_progress"})
    update(session, {"sessionUpdate": "subagent_spawned", "subagentSessionId": CURSOR_CHILD,
                     "name": "generalPurpose", "task": "Read notes.txt.", "capabilities": {}, "_meta": meta})
    update(CURSOR_CHILD, {"sessionUpdate": "tool_call", "toolCallId": "child-read", "title": "Read File",
                          "kind": "read", "status": "pending", "rawInput": {}})
    update(CURSOR_CHILD, {"sessionUpdate": "tool_call_update", "toolCallId": "child-read",
                          "title": "Read notes.txt", "rawInput": {"path": "notes.txt"}})
    update(CURSOR_CHILD, {"sessionUpdate": "tool_call_update", "toolCallId": "child-read",
                          "status": "completed", "rawOutput": {"content": "hello\n"}})
    chunk(CURSOR_CHILD, "notes.txt says hello.")
    update(session, {"sessionUpdate": "subagent_state_update", "subagentSessionId": CURSOR_CHILD,
                     "state": "completed", "_meta": meta})
    update(session, {"sessionUpdate": "tool_call_update", "toolCallId": TASK_CALL, "status": "completed",
                     "rawOutput": {"durationMs": 4440, "isBackground": False}})
    state["requests"] += 1
    send({"id": state["requests"], "method": "cursor/task", "params": {
        "toolCallId": TASK_CALL, "description": "Read the notes", "prompt": "Read notes.txt.",
        "subagentType": "unspecified", "durationMs": 4440}})
    chunk(session, "The helper read it.")
    finish()


def send(message):
    sys.stdout.write(json.dumps({"jsonrpc": "2.0", **message}) + "\n")
    sys.stdout.flush()


def update(session, body):
    send({"method": "session/update", "params": {"sessionId": session, "update": body}})


def chunk(session, text):
    update(session, {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}})


def thought(session, text):
    update(session, {"sessionUpdate": "agent_thought_chunk", "content": {"type": "text", "text": text}})


def think(session):
    thought(session, "Which ")
    thought(session, "file?")
    chunk(session, "Reading.")
    thought(session, "Found it.")
    chunk(session, "In ")
    thought(session, "\n ")
    chunk(session, "auth.rs.")
    thought(session, "Checking it.")
    update(session, {"sessionUpdate": "tool_call", "toolCallId": "read-1", "title": "Read",
                     "kind": "read", "status": "in_progress", "rawInput": {"path": "auth.rs"}})
    update(session, {"sessionUpdate": "tool_call_update", "toolCallId": "read-1",
                     "status": "completed",
                     "content": [{"type": "content", "content": {"type": "text", "text": "ok"}}]})
    thought(session, "It holds.")
    finish()


def child_notice(session, child, title, body):
    """What OpenCode tells a client that asked to hear of its sub-agents."""
    send({"method": "opencode/session/child_update", "params": {
        "rootSessionId": session, "childSessionId": child, "parentSessionId": session,
        "depth": 1, "title": title, **body}})


def marked(child, title, body):
    """A sub-agent's update as OpenCode marks it on the agent's own stream."""
    return {**body, "_meta": {"opencode/child-session": {
        "id": child, "parentID": "acp-1", "depth": 1, "title": title}}}


def subagent_update(session, body):
    if state["subagents"]:
        update(session, {"sessionUpdate": "subagent_update", "sessionId": CHILD, **body})


def spawn(session, slow):
    """A sub-agent as the protocol has it: announced, then at work under its own session."""
    chunk(session, "I will ask a helper.")
    subagent_update(session, {"capabilities": {}})
    subagent_update(session, {"title": "Explorer 1", "description": "explorer"})
    update(session, {"sessionUpdate": "session_message", "messageId": "m1", "senderSessionId": session,
                     "recipientSessionId": CHILD, "content": [{"type": "text", "text": "Find the README."}]})
    subagent_update(session, {"state": {"state": "running"}})
    chunk(CHILD, "Looking.")
    # What it uses is its own, not the agent's.
    update(CHILD, {"sessionUpdate": "usage_update", "used": 99, "size": 100})
    state["child"] = "slow" if slow else "asking"
    if slow:
        return
    update(CHILD, {"sessionUpdate": "tool_call", "toolCallId": "child-call", "title": "Terminal",
                   "kind": "execute", "status": "pending", "rawInput": {"command": "cat README.md"}})
    state["requests"] += 1
    state["permission_id"] = state["requests"]
    state["session"] = session
    send({"id": state["requests"], "method": "session/request_permission", "params": {
        "sessionId": CHILD,
        "toolCall": {"toolCallId": "child-call", "title": "Terminal", "kind": "execute",
                     "rawInput": {"command": "cat README.md"}},
        "options": [{"optionId": "allow", "name": "Allow", "kind": "allow_once"},
                    {"optionId": "reject", "name": "Reject", "kind": "reject_once"}]}})


def child_answered(result):
    session = state["session"]
    allowed = result["outcome"].get("optionId") == "allow"
    update(CHILD, {"sessionUpdate": "tool_call_update", "toolCallId": "child-call",
                   "status": "completed" if allowed else "failed",
                   "content": [{"type": "content", "content": {"type": "text", "text": "demo"}}]})
    chunk(CHILD, "Found it: demo.")
    subagent_update(session, {"state": {"state": "idle", "stopReason": "end_turn"}})
    state["child"] = None
    chunk(session, "The helper is done.")
    update(session, {"sessionUpdate": "usage_update", "used": 1, "size": 2})
    finish()


def subagent_call(session, call, description):
    update(session, {"sessionUpdate": "tool_call", "toolCallId": call, "name": "subagent",
                     "title": "subagent", "kind": "think", "status": "pending", "rawInput": {}})
    update(session, {"sessionUpdate": "tool_call_update", "toolCallId": call, "status": "in_progress",
                     "kind": "think", "title": "subagent",
                     "rawInput": {"agent": "explore", "description": description, "prompt": "Look for it."}})


def permission_details(session):
    """Approval shapes from codex-acp, with synthetic tool inputs and paths."""
    update(session, {"sessionUpdate": "tool_call", "toolCallId": "edit", "title": "Editing files",
                     "kind": "edit", "status": "in_progress", "content": [
                         {"type": "diff", "path": "/work/note.txt", "oldText": None,
                          "newText": "hello\n", "_meta": {"kind": "add"}},
                         {"type": "diff", "path": "/work/obsolete.txt", "oldText": "old\n",
                          "newText": "", "_meta": {"kind": "delete"}}]})
    update(session, {"sessionUpdate": "tool_call", "toolCallId": "mcp", "title": "mcp.demo.echo",
                     "kind": "execute", "status": "in_progress",
                     "rawInput": {"server": "demo", "tool": "echo", "arguments": {"value": "hi"}}})
    state["detail_requests"] = {}
    state["session"] = session
    for call in [
        {"toolCallId": "edit", "title": "Edit files", "kind": "edit", "status": "pending",
         "locations": [{"path": "/work/note.txt"}, {"path": "/work/obsolete.txt"}]},
        {"toolCallId": "mcp", "kind": "execute", "status": "pending"},
        {"toolCallId": "unknown", "kind": "execute", "rawInput": {}},
    ]:
        state["requests"] += 1
        call_id = call["toolCallId"]
        state["detail_requests"][state["requests"]] = call_id
        send({"id": state["requests"], "method": "session/request_permission", "params": {
            "sessionId": session, "toolCall": call,
            "options": [{"optionId": "allow-" + call_id, "name": "Allow", "kind": "allow_once"},
                        {"optionId": "reject-" + call_id, "name": "Reject", "kind": "reject_once"}]}})


CODEX_CALL = {"toolCallId": "call_1", "kind": "execute", "title": "swarmed: read_session",
              "rawInput": {"server": "swarmed", "tool": "read_session", "arguments": {"session_id": 7}},
              "_meta": {"is_mcp_tool_call": True}}
CODEX_ASKS = {"is_mcp_tool_approval": True}
# How a request for one of Swarmed's session tools can look: the call reported before it, if one is,
# the request's own `toolCall`, and its `_meta`. First one with a title and one with a `name` as Claude
# Code names the tool, then as agents send it, with made-up values: codex-acp 2.18.0, Grok Build
# 1.0.122, Antigravity 1.6.7 and OpenCode 2.7.0. Grok names the session that asks: here its own.
SESSION_TOOL_ASKS = {
    "titled": (None, {"toolCallId": "call_1", "kind": "other", "status": "pending",
                      "title": "mcp__swarmed__read_session", "rawInput": {"session_id": 7}}, None),
    "named": (None, {"toolCallId": "call_1", "kind": "other", "status": "pending",
                     "name": "mcp__swarmed__read_session", "title": "Read a session",
                     "rawInput": {"session_id": 7}}, None),
    "codex": (CODEX_CALL, {"toolCallId": "call_1", "kind": "execute", "status": "pending"}, CODEX_ASKS),
    "codex elicitation": (None, {
        "toolCallId": "elicitation:s1:swarmed:1", "kind": "execute", "status": "pending",
        "title": "MCP tool call approval",
        "rawInput": {"serverName": "swarmed",
                     "description": "Allow the swarmed MCP server to run tool \"list_sessions\"?",
                     "schema": {"type": "object", "properties": {}}}}, CODEX_ASKS),
    "grok": (None, {
        "toolCallId": "call_1", "kind": "other", "title": "swarmed__read_session",
        "rawInput": {"variant": "UseTool", "tool_name": "swarmed__read_session",
                     "tool_input": {"session_id": 7}},
        "_meta": {"x.ai/tool": {"version": 1, "name": "use_tool", "kind": "use_tool",
                                "namespace": "grok_build", "label": "Use Tool", "read_only": False},
                  "x.ai/requestingSessionId": "acp-1"}}, None),
    "grok direct": (None, {
        "toolCallId": "call_1", "kind": "other", "title": "swarmed__read_session",
        "rawInput": {"variant": "MCPTool", "tool_name": "swarmed__read_session",
                     "tool_input": {"session_id": 7}},
        "_meta": {"x.ai/tool": {"version": 1, "name": "swarmed__read_session", "kind": "other",
                                "namespace": "mcp", "label": "Tool", "read_only": False},
                  "x.ai/requestingSessionId": "acp-1"}}, None),
    "antigravity": (None, {
        "toolCallId": "call_1", "name": "call_mcp_tool", "kind": "execute",
        "title": "MCP Tool read_session",
        "rawInput": {"ServerName": "swarmed", "ToolName": "read_session",
                     "Arguments": {"session_id": 7}}}, None),
    "opencode": (None, {
        "toolCallId": "call_1", "name": "execute", "title": "execute", "kind": "other", "status": "pending",
        "rawInput": {"code": "return await tools.swarmed.read_session({ session_id: 7 })"}}, None),
    "opencode direct": (None, {
        "toolCallId": "call_1", "name": "swarmed_read_session", "title": "swarmed_read_session",
        "kind": "other", "status": "pending", "rawInput": {"session_id": 7}}, None),
}


CALL_WORDS = ["title", "name", "kind"]
# What the call of "called" is handed: what a plan and questions hold, and a note besides.
CALLED_WITH = {"plan": "1. Look it up.",
               "questions": [{"question": "Which one?", "header": "Pick", "multiSelect": False,
                              "options": [{"label": "A", "description": "The first"},
                                          {"label": "B", "description": "The second"}]}],
               "note": "Kept whole."}


def called(session, word, name):
    words = {key: name for key in CALL_WORDS if word in (key, "all")}
    call = {"toolCallId": "call-1", "kind": "execute", **words, "status": "pending",
            "rawInput": CALLED_WITH}
    update(session, {"sessionUpdate": "tool_call", **call})
    asks_to_use(session, call)


def reads(session, read, server):
    update(session, {"sessionUpdate": "tool_call", "toolCallId": "read", "kind": "execute",
                     "title": "mcp.%s.read_session" % server, "status": "in_progress",
                     "rawInput": {"server": server, "tool": "read_session",
                                  "arguments": {"session_id": int(read)}},
                     "_meta": {"is_mcp_tool_call": True}})


def session_tool(session, way):
    earlier, call, meta = SESSION_TOOL_ASKS[way]
    if earlier:
        update(session, {"sessionUpdate": "tool_call", **earlier})
    asks_to_use(session, call, meta)


def asks_to_use(session, call, meta=None):
    """Asks permission for `call`, whose outcome `on_permission_answer` reports."""
    state["requests"] += 1
    state["permission_id"] = state["requests"]
    state["session"] = session
    state["tool"] = call["toolCallId"]
    params = {"sessionId": session, "toolCall": call,
              "options": [{"optionId": "allow", "name": "Allow", "kind": "allow_once"},
                          {"optionId": "reject", "name": "Reject", "kind": "reject_once"}]}
    if meta:
        params["_meta"] = meta
    send({"id": state["requests"], "method": "session/request_permission", "params": params})


def detail_answered(request_id, result):
    call_id = state["detail_requests"].pop(request_id)
    outcome = result["outcome"]
    chunk(state["session"], "%s: %s; " % (call_id, outcome.get("optionId", outcome["outcome"])))
    if not state["detail_requests"]:
        finish()


def subagent_returns(session, call, child):
    update(session, {"sessionUpdate": "tool_call_update", "toolCallId": call, "status": "completed",
                     "content": [{"type": "content", "content": {"type": "text",
                                  "text": "The subagent is working in the background (sessionID: %s)." % child}}],
                     "rawOutput": {"metadata": {"sessionID": child, "status": "running"}}})


def delegate(session):
    """A sub-agent as OpenCode has it, told of in notifications of its own."""
    if not state["child_updates"]:
        chunk(session, "You did not ask to hear of sub-agents.")
        return finish()
    title = "Find auth code"
    subagent_call(session, "call_sub", title)
    child_notice(session, "ses_C", title, {"type": "status", "status": "created"})
    child_notice(session, "ses_C", title, {"type": "status", "status": "running"})
    subagent_returns(session, "call_sub", "ses_C")
    child_notice(session, "ses_C", title, {"type": "update", "update": marked("ses_C", title, {
        "sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "Reading."}})})
    child_notice(session, "ses_C", title, {"type": "update", "update": marked("ses_C", title, {
        "sessionUpdate": "tool_call", "toolCallId": "ses_C:call_1", "title": title + ": read", "kind": "read",
        "status": "pending", "rawInput": {"path": "auth.rs"}})})
    child_notice(session, "ses_C", title, {"type": "update", "update": marked("ses_C", title, {
        "sessionUpdate": "tool_call_update", "toolCallId": "ses_C:call_1", "status": "completed",
        "content": [{"type": "content", "content": {"type": "text", "text": "fn login"}}]})})
    chunk(session, "It works on it.")
    finish()
    time.sleep(0.2)
    child_notice(session, "ses_C", title, {"type": "update", "update": marked("ses_C", title, {
        "sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "Found it in auth.rs."}})})
    child_notice(session, "ses_C", title, {"type": "status", "status": "completed"})
    # Its end wakes the agent, which reads what it handed back.
    chunk(session, "The helper found it.")
    update(session, {"sessionUpdate": "usage_update", "used": 3, "size": 4})


def inline(session):
    """A sub-agent as OpenCode has it, to a client that did not ask to hear of them."""
    title = "Count lines"
    subagent_call(session, "call_in", title)
    update(session, marked("ses_I", title, {"sessionUpdate": "agent_message_chunk",
                                            "content": {"type": "text", "text": "Counting."}}))
    update(session, marked("ses_I", title, {"sessionUpdate": "tool_call", "toolCallId": "ses_I:call_1",
                                            "title": title + ": wc", "kind": "execute", "status": "completed",
                                            "rawInput": {"command": "wc -l"}}))
    subagent_returns(session, "call_in", "ses_I")
    chunk(session, "Asked.")
    finish()


def shell(session):
    """A shell left running, as OpenCode reports one: its call ends, and nothing tells its end."""
    update(session, {"sessionUpdate": "tool_call", "toolCallId": "call_sh", "title": "shell", "kind": "execute",
                     "status": "pending", "rawInput": {}})
    update(session, {"sessionUpdate": "tool_call_update", "toolCallId": "call_sh", "status": "in_progress",
                     "title": "pnpm dev", "rawInput": {"command": "pnpm dev", "background": True}})
    update(session, {"sessionUpdate": "tool_call_update", "toolCallId": "call_sh", "status": "completed",
                     "content": [{"type": "content", "content": {"type": "text",
                                  "text": "Command moved to the background (shell ID: sh_X)."}}],
                     "rawOutput": {"metadata": {"status": "running", "truncated": False, "shellID": "sh_X"}}})
    chunk(session, "It runs.")
    finish()
    if os.environ.get("FAKE_ACP_SHELL_ENDS") == "1":
        time.sleep(0.2)
        chunk(session, "The dev server stopped.")
        update(session, {"sessionUpdate": "usage_update", "used": 3, "size": 4})


def notice(session, body):
    """What Grok Build tells of its session beside the protocol's updates."""
    send({"method": "_x.ai/session_notification", "params": {"sessionId": session, "update": body}})


# As Grok Build 1.0.92 says how its task stands. Seen: `running`, then `completed` with exit code
# 0, or `failed` with exit code 1 for `false`, the signal null; every list names every task.
GROK_TASK = {"task_id": "task_1", "command": "pnpm build", "description": "Build the app",
             "cwd": "/w", "kind": "bash", "output_file": "/w/.grok/terminal/call_bg.log"}
# As Grok Build 1.0.92 sums up a turn it took up by itself on a warm cache.
GROK_USAGE = {"inputTokens": 22324, "outputTokens": 133, "totalTokens": 22457,
              "cachedReadTokens": 22144, "cacheCreationTokens": 0, "reasoningTokens": 132}
GROK_TICKS = os.environ.get("FAKE_ACP_GROK_TICKS")
# The same, with what it cost, as "background" sums up its turns.
GROK_PRICED = {**GROK_USAGE, "costUsdTicks": int(GROK_TICKS)} if GROK_TICKS else GROK_USAGE


def grok_cost(session, how):
    """A turn answered as Grok Build 1.0.92 answers one: its usage under `_meta`, priced in ticks
    where the server priced every call."""
    usage = {**GROK_USAGE, "modelCalls": 1, "numTurns": 1}
    if how == "partial":
        usage.update({"costUsdTicks": 1_000_000_000, "costIsPartial": True})
    elif how:
        usage["costUsdTicks"] = int(how)
    chunk(session, "ok")
    send({"id": state["pending_prompt"], "result": {"stopReason": "end_turn", "_meta": {
        "sessionId": session, "modelId": "grok-4.7", "usage": usage}}})
    state["pending_prompt"] = None


def background(session):
    """A command run in the background, as Grok Build 1.0.92 tells of one, start to end."""
    update(session, {"sessionUpdate": "tool_call", "toolCallId": "call_bg", "title": "run_terminal_command",
                     "rawInput": {"command": "pnpm build", "description": "Build the app", "block_until_ms": 0}})
    update(session, {"sessionUpdate": "tool_call_update", "toolCallId": "call_bg", "kind": "execute",
                     "title": "Execute `pnpm build`",
                     "rawInput": {"variant": "Bash", "command": "pnpm build", "description": "Build the app",
                                  "is_background": False, "block_until_ms": 0}})
    send({"method": "_x.ai/task_backgrounded", "params": {"sessionId": session, "update": {
        "sessionUpdate": "task_backgrounded", "tool_call_id": "call_bg", "task_id": "task_1",
        "command": "pnpm build", "background_reason": "requested"}}})
    notice(session, {"sessionUpdate": "background_tasks", "tasks": [{**GROK_TASK, "status": "running"}]})
    update(session, {"sessionUpdate": "tool_call_update", "toolCallId": "call_bg", "status": "completed",
                     "title": "[bg] pnpm build (task_1)",
                     "content": [{"type": "content", "content": {"type": "text",
                                  "text": "Background task task_1 started"}}],
                     "rawOutput": {"type": "BackgroundTaskStarted", "task_id": "task_1", "task_type": "bash",
                                   "status": "running", "command": "pnpm build"}})
    chunk(session, "ok")
    notice(session, {"sessionUpdate": "turn_completed", "prompt_id": "p1", "stop_reason": "end_turn",
                     "usage": GROK_PRICED})
    finish()
    # A word of a turn over while nothing the agent took up by itself is under way: it ends none.
    notice(session, {"sessionUpdate": "turn_completed", "prompt_id": "p1", "stop_reason": "end_turn",
                     "usage": GROK_PRICED})
    time.sleep(0.2)
    # The command's output, on its call that ended long ago, then how it ended. Grok 1.0.92 sent
    # that output for a command that ended after the turn, and none for ones that ended within it.
    update(session, {"sessionUpdate": "tool_call_update", "toolCallId": "call_bg",
                     "content": [{"type": "content", "content": {"type": "text", "text": "built\n"}}],
                     "rawOutput": {"type": "Bash", "exit_code": 0, "command": "pnpm build"}})
    send({"method": "_x.ai/task_completed", "params": {"sessionId": session, "update": {
        "sessionUpdate": "task_completed", "task_snapshot": {"task_id": "task_1", "exit_code": 0}}}})
    notice(session, {"sessionUpdate": "background_tasks",
                     "tasks": [{**GROK_TASK, "status": "completed", "exit_code": 0}]})
    # A sub-agent's turn ends under its own session: that is not the agent's.
    notice("child-1", {"sessionUpdate": "turn_completed", "prompt_id": "c1", "stop_reason": "end_turn",
                       "usage": GROK_PRICED})
    chunk(session, "finished")
    notice(session, {"sessionUpdate": "turn_completed", "prompt_id": "task-completed-task_1",
                     "stop_reason": "end_turn", "usage": GROK_PRICED})


# A sub-agent of Grok Build's, as 1.0.92 tells of one: its session is its id too.
GROK_CHILD = "019a-grok-child"
GROK_SPAWN = "call-spawn"
GROK_HELPER = "Run the tests"
GROK_ASKED = "Run `pnpm test` in the background, then reply exactly SUBAGENT_DONE."
GROK_TOOL = {"x.ai/tool": {"version": 1, "name": "spawn_subagent", "kind": "task", "namespace": "grok_build",
                           "label": "Subagent", "read_only": False}}
GROK_CHILD_TASK = {"task_id": "task_c", "command": "pnpm test", "description": "Run the tests",
                   "cwd": "/w", "kind": "bash", "output_file": "/w/.grok/terminal/call_child.log"}
GROK_FOREGROUND = os.environ.get("FAKE_ACP_GROK_FOREGROUND") == "1"
GROK_FINISH_IN_TURN = os.environ.get("FAKE_ACP_GROK_FINISH_IN_TURN") == "1"
GROK_ASK_LATE = os.environ.get("FAKE_ACP_GROK_ASK_LATE") == "1"


def grok_ask(session, tool_call, asking):
    """A permission request of Grok Build's, with the options it offers, from session `asking`.

    Seen with Grok 1.0.92 and 1.0.122, with a stand-in model and without a sign-in: every request
    came on the agent's own session and named the one that asks in its tool call's `_meta`, never
    in the request's own."""
    state["requests"] += 1
    state["permission_id"] = state["requests"]
    named = {**tool_call, "_meta": {**tool_call.get("_meta", {}), "x.ai/requestingSessionId": asking}}
    params = {"sessionId": session, "toolCall": named,
              "options": [{"optionId": "allow-once", "name": "Yes, run this subagent", "kind": "allow_once"},
                          {"optionId": "reject-once", "name": "No", "kind": "reject_once"}]}
    send({"id": state["requests"], "method": "session/request_permission", "params": params})


def grok_subagent(session):
    """A sub-agent as Grok Build 1.0.92 starts one: its call, retitled, which asks permission."""
    background = not GROK_FOREGROUND
    state["session"] = session
    chunk(session, "I'll launch a helper.")
    update(session, {"sessionUpdate": "tool_call", "toolCallId": GROK_SPAWN, "title": "spawn_subagent",
                     "rawInput": {"description": GROK_HELPER, "prompt": GROK_ASKED, "background": background},
                     "_meta": {**GROK_TOOL, "subagentBackground": background}})
    retitled = {"toolCallId": GROK_SPAWN, "kind": "other", "title": GROK_HELPER, "locations": [],
                "rawInput": {"variant": "Task", "prompt": GROK_ASKED, "description": GROK_HELPER,
                             "run_in_background": background, "task_id": None},
                "_meta": GROK_TOOL}
    update(session, {"sessionUpdate": "tool_call_update", **retitled})
    state["grok"] = "spawn"
    # As seen of a request of Grok's own: it names its own session as the one asking.
    grok_ask(session, retitled, asking=session)


def grok_spawned(session):
    notice(session, {"sessionUpdate": "subagent_spawned", "subagent_id": GROK_CHILD,
                     "attempt_id": "at1.0001", "parent_session_id": session, "parent_prompt_id": "p1",
                     "child_session_id": GROK_CHILD, "subagent_type": "general-purpose",
                     "description": GROK_HELPER, "effective_context_source": "new", "model": "grok-4.7",
                     "agentAddress": "aa1.0001"})
    # What it was asked, which Grok sends it as the user's words: not shown.
    update(GROK_CHILD, {"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": GROK_ASKED},
                        "_meta": {"modelId": "grok-4.7", "promptIndex": 0}})


def grok_child_done(session, will_wake):
    """The sub-agent's last words and the end of its turn, then Grok's word that it finished."""
    chunk(GROK_CHILD, "SUBAGENT_DONE")
    notice(GROK_CHILD, {"sessionUpdate": "turn_completed", "prompt_id": "c1", "stop_reason": "end_turn",
                        "usage": GROK_USAGE})
    notice(session, {"sessionUpdate": "subagent_finished", "subagent_id": GROK_CHILD, "attempt_id": "at1.0001",
                     "child_session_id": GROK_CHILD, "status": "completed", "tool_calls": 1, "turns": 1,
                     "duration_ms": 6027, "tokens_used": 10987, "output": "SUBAGENT_DONE",
                     "will_wake": will_wake})


def grok_wakes(session):
    """The turn Grok takes up by itself for a sub-agent that finished, and its word that it is over."""
    chunk(session, "The helper is done.")
    notice(session, {"sessionUpdate": "turn_completed", "prompt_id": "subagent-completed-" + GROK_CHILD,
                     "stop_reason": "end_turn", "usage": GROK_USAGE})


def grok_root_done(session):
    chunk(session, "ROOT_DONE")
    notice(session, {"sessionUpdate": "turn_completed", "prompt_id": "p1", "stop_reason": "end_turn",
                     "usage": GROK_USAGE})
    finish()


def grok_spawn_answered(result):
    session = state["session"]
    if result["outcome"].get("optionId") != "allow-once":
        state["grok"] = None
        update(session, {"sessionUpdate": "tool_call_update", "toolCallId": GROK_SPAWN, "status": "failed"})
        chunk(session, "ROOT_REFUSED")
        return finish()
    if GROK_FOREGROUND:
        state["grok"] = None
        # The call stays open while the sub-agent works, and ends with what it handed back.
        grok_spawned(session)
        grok_child_done(session, will_wake=False)
        output = {"type": "SubagentCompleted", "output": "SUBAGENT_DONE", "subagent_id": GROK_CHILD,
                  "subagent_type": "general-purpose", "tool_calls": 1, "turns": 1, "duration_ms": 6027,
                  "worktree_path": None, "resume_from_hint": GROK_CHILD}
        text = "SUBAGENT_DONE\n\n<subagent_meta>id=%s, tool_calls=1, turns=1</subagent_meta>" % GROK_CHILD
        update(session, {"sessionUpdate": "tool_call_update", "toolCallId": GROK_SPAWN, "status": "completed",
                         "content": [{"type": "content", "content": {"type": "text", "text": text}}],
                         "rawOutput": output})
        return grok_root_done(session)
    text = ("Subagent started in background.\nsubagent_id: %s\ndescription: %s\n\nWhen you need its result, "
            "use get_command_or_subagent_output with task_ids=[\"%s\"] and a positive timeout_ms."
            % (GROK_CHILD, GROK_HELPER, GROK_CHILD))
    update(session, {"sessionUpdate": "tool_call_update", "toolCallId": GROK_SPAWN, "status": "completed",
                     "content": [{"type": "content", "content": {"type": "text", "text": text}}],
                     "rawOutput": {"type": "Text", "text": text}})
    grok_spawned(session)
    if GROK_FINISH_IN_TURN:
        state["grok"] = None
        grok_child_done(session, will_wake=True)
        grok_root_done(session)
        return grok_wakes(session)
    chunk(GROK_CHILD, "I'll run the tests in the background.")
    command = {"command": "pnpm test", "description": "Run the tests", "block_until_ms": 0}
    update(GROK_CHILD, {"sessionUpdate": "tool_call", "toolCallId": "call_child", "title": "run_terminal_command",
                        "rawInput": command,
                        "_meta": {"x.ai/tool": {"version": 1, "name": "run_terminal_command", "kind": "execute"}}})
    state["grok"] = "child"
    if GROK_ASK_LATE:
        grok_root_done(session)
        time.sleep(0.2)
    # As seen of a sub-agent's request: on the agent's own session, naming the sub-agent's. One
    # under the sub-agent's own session is what the protocol's shape sends ("spawn").
    grok_ask(session, {"toolCallId": "call_child", "kind": "execute", "title": "Execute `pnpm test`",
                       "rawInput": {"variant": "Bash", **command, "is_background": False},
                       "_meta": {"x.ai/tool": {"version": 1, "name": "run_terminal_command", "kind": "execute",
                                               "namespace": "grok_build", "label": "Run Command",
                                               "read_only": False, "input": command}}},
             asking=GROK_CHILD)


def grok_child_answered(result):
    session = state["session"]
    state["grok"] = None
    if result["outcome"].get("optionId") != "allow-once":
        update(GROK_CHILD, {"sessionUpdate": "tool_call_update", "toolCallId": "call_child", "status": "failed"})
        return None if GROK_ASK_LATE else grok_root_done(session)
    notice(GROK_CHILD, {"sessionUpdate": "background_tasks", "tasks": [{**GROK_CHILD_TASK, "status": "running"}]})
    update(GROK_CHILD, {"sessionUpdate": "tool_call_update", "toolCallId": "call_child", "status": "completed",
                        "title": "[bg] pnpm test (task_c)",
                        "content": [{"type": "content", "content": {"type": "text",
                                     "text": "Background task task_c started"}}],
                        "rawOutput": {"type": "BackgroundTaskStarted", "task_id": "task_c", "task_type": "bash",
                                      "status": "running", "command": "pnpm test"}})
    if not GROK_ASK_LATE:
        grok_root_done(session)
    time.sleep(0.2)
    notice(GROK_CHILD, {"sessionUpdate": "background_tasks",
                        "tasks": [{**GROK_CHILD_TASK, "status": "completed", "exit_code": 0}]})
    grok_child_done(session, will_wake=True)
    grok_wakes(session)


def printed(session):
    """A command whose output comes only in `_meta`, as Codex sends it to most clients."""
    update(session, {"sessionUpdate": "tool_call", "toolCallId": "call_ls", "title": "ls", "kind": "execute",
                     "status": "in_progress", "rawInput": {"command": "ls"},
                     "content": [{"type": "terminal", "terminalId": "call_ls"}]})
    for data in ("README.md\n", "src\n"):
        update(session, {"sessionUpdate": "tool_call_update", "toolCallId": "call_ls",
                         "_meta": {"terminal_output_delta": {"data": data, "terminal_id": "call_ls"}}})
    update(session, {"sessionUpdate": "tool_call_update", "toolCallId": "call_ls", "status": "completed",
                     "_meta": {"terminal_exit": {"exit_code": 0, "signal": None, "terminal_id": "call_ls"}}})
    finish()


# A PNG of two by two pixels, in base64.
SCREENSHOT = ("iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAE0lEQVR42mPQiDoBRAxA/"
              "OHDBwAlUgav0sDuFwAAAABJRU5ErkJggg==")


def screenshot(session):
    """A tool call whose content holds an image, as an MCP tool's result reaches ACP."""
    update(session, {"sessionUpdate": "tool_call", "toolCallId": "call_shot",
                     "title": "browser_take_screenshot", "kind": "other", "status": "in_progress",
                     "rawInput": {"type": "png"}})
    update(session, {"sessionUpdate": "tool_call_update", "toolCallId": "call_shot",
                     "status": "completed", "content": [
                         {"type": "content", "content": {"type": "text", "text": "Took the screenshot"}},
                         {"type": "content", "content": {"type": "image", "data": SCREENSHOT,
                                                          "mimeType": "image/png"}},
                     ]})
    chunk(session, "The page looks right.")
    finish()


def finish(stop_reason="end_turn", usage=None):
    result = {"stopReason": stop_reason}
    if usage is not None:
        result["usage"] = usage
    send({"id": state["pending_prompt"], "result": result})
    state["pending_prompt"] = None


def on_prompt(request_id, params):
    session = params["sessionId"]
    text = params["prompt"][0]["text"]
    state["pending_prompt"] = request_id
    if HEARD:
        with open(HEARD, "a") as heard:
            heard.write(text)
    if text.startswith("git: "):
        ran = subprocess.run(["git", *shlex.split(text)[1:]], stdin=subprocess.DEVNULL,
                             stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        chunk(session, "git ended with %d: %s" % (ran.returncode, ran.stdout))
        finish()
    elif text == "guidance":
        # Whatever came with the message besides the user's own words.
        extra = [block["text"] for block in params["prompt"][1:]]
        chunk(session, "guidance: " + ("yes" if any("html-view" in e for e in extra) else "none"))
        finish()
    elif text == "mcp":
        chunk(session, "servers: " + ", ".join(state.get("servers", [])))
        finish()
    elif text == "mcp args":
        # What each server runs, never what its variables hold.
        runs = ["%s: %s" % (server["name"], " ".join([server.get("command", "")] + server.get("args", [])))
                for server in state.get("given", [])]
        chunk(session, "; ".join(runs))
        finish()
    elif text == "guidance browser":
        extra = [block["text"] for block in params["prompt"][1:]]
        chunk(session, "browser: " + ("yes" if any("SWARMED_BROWSER" in e for e in extra) else "none"))
        finish()
    elif text == "model":
        chunk(session, "model: " + state.get("model", "fake/default"))
        finish()
    elif text.startswith("make a plan"):
        make_plan(session, text.split()[3:])
    elif text == "plan after":
        chunk(session, "Done for now.")
        finish()
        make_plan(session)
    elif text == "task":
        cursor_task(session)
    elif text == "settings":
        chunk(session, "set: " + ", ".join(state["set"]))
        state["set"] = []
        finish()
    elif text == "key":
        chunk(session, "key: " + os.environ.get("OPENROUTER_API_KEY", "none"))
        finish()
    elif text == "wake":
        chunk(session, "I will tell you when the timer goes off.")
        finish()
        time.sleep(0.2)
        update(session, {"sessionUpdate": "tool_call_update", "toolCallId": "timer",
                         "title": "Timer", "status": "completed"})
        chunk(session, "The timer went off.")
        update(session, {"sessionUpdate": "usage_update", "used": 3, "size": 4})
    elif text == "think later":
        chunk(session, "I will tell you when the timer goes off.")
        finish()
        time.sleep(0.2)
        thought(session, "The timer went off.")
        chunk(session, "It went off.")
        update(session, {"sessionUpdate": "usage_update", "used": 3, "size": 4})
    elif text == "linger":
        chunk(session, "Done for now.")
        finish()
        time.sleep(0.2)
        update(session, {"sessionUpdate": "tool_call", "toolCallId": "late", "title": "Watching",
                         "kind": "other", "status": "in_progress", "rawInput": {"for": "ever"}})
    elif text == "slow":
        chunk(session, "working")
    elif text in ("spawn", "spawn slow"):
        spawn(session, text == "spawn slow")
    elif text == "delegate":
        delegate(session)
    elif text == "inline":
        inline(session)
    elif text == "shell":
        shell(session)
    elif text == "background":
        background(session)
    elif text == "grok subagent":
        grok_subagent(session)
    elif text == "printed":
        printed(session)
    elif text == "screenshot":
        screenshot(session)
    elif text == "think":
        think(session)
    elif text == "usage":
        chunk(session, "hi")
        finish(usage=WARM_USAGE)
    elif text == "slow usage":
        state["usage_on_cancel"] = True
        chunk(session, "working")
    elif text.startswith("grok cost"):
        grok_cost(session, text[len("grok cost"):].strip())
    elif text == "permission details":
        permission_details(session)
    elif text.startswith("called "):
        called(session, *text.split(" ")[1:])
    elif text.startswith("reads "):
        reads(session, *text[len("reads "):].split(" as "))
    elif text.startswith("session tool "):
        session_tool(session, text[len("session tool "):])
    elif text == "fail":
        send({"id": request_id, "error": {"code": -32000, "message": "auth_required"}})
        state["pending_prompt"] = None
    elif text.startswith("run:"):
        command = text[4:].strip()
        detail = os.environ.get("FAKE_ACP_PERMISSION_INPUT")
        tool_input = {"command": command}
        if detail == "context":
            tool_input["cwd"] = "/before"
        state["tool"] = "call-1"
        chunk(session, "I will run it.")
        # As some real agents do: announce the call first, send its arguments in an update.
        update(session, {"sessionUpdate": "tool_call", "toolCallId": "call-1", "title": "Terminal",
                         "kind": "execute", "status": "pending", "rawInput": {}})
        update(session, {"sessionUpdate": "tool_call_update", "toolCallId": "call-1",
                         "status": "in_progress", "rawInput": tool_input})
        state["requests"] += 1
        state["permission_id"] = state["requests"]
        title = command if TITLE_COMMAND else "Terminal"
        request = {"toolCallId": "call-1", "title": title, "kind": "execute",
                   "rawInput": {"command": command}}
        if detail == "missing":
            del request["rawInput"]
        elif detail in ("null", "empty"):
            request["rawInput"] = None if detail == "null" else {}
        elif detail == "context":
            request["rawInput"] = {"cwd": "/work"}
        send({"id": state["requests"], "method": "session/request_permission", "params": {
            "sessionId": session,
            "toolCall": request,
            "options": [{"optionId": "allow", "name": "Allow", "kind": "allow_once"},
                        {"optionId": "reject", "name": "Reject", "kind": "reject_once"}]}})
        state["session"] = session
    elif ANSWER is not None:
        chunk(session, ANSWER.replace("{mode}", state.get("mode", MODES[0] if MODES else "none")))
        finish()
    else:
        chunk(session, "echo: ")
        chunk(session, text)
        if MODES:
            chunk(session, " (mode: %s)" % state.get("mode", MODES[0]))
        update(session, {"sessionUpdate": "usage_update", "used": 1, "size": 2,
                         "cost": {"amount": 0.5, "currency": "USD"}})
        finish()


def on_permission_answer(result):
    session = state["session"]
    outcome = result["outcome"]
    allowed = outcome.get("optionId") == "allow"
    update(session, {"sessionUpdate": "tool_call_update", "toolCallId": state["tool"],
                     "status": "completed" if allowed else "failed",
                     "content": [{"type": "content", "content": {"type": "text",
                                                               "text": "ok" if allowed else outcome["outcome"]}}]})
    chunk(session, "ran it" if allowed else "not allowed")
    finish()


def describe(server):
    kind = server.get("type", "stdio")
    secrets = server.get("headers") or server.get("env") or []
    return "%s(%s, %d set)" % (server["name"], kind, len(secrets))


def typed(session, text):
    update(session, {"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": text}})


def replay(session):
    """What a real agent replays of a conversation as it loads it, before it answers."""
    typed(session, "earlier ")
    typed(session, "question")
    thought(session, "Looking.")
    chunk(session, "earlier answer")
    update(session, {"sessionUpdate": "tool_call", "toolCallId": "call-old", "title": "Terminal",
                     "kind": "execute", "status": "pending", "rawInput": {"command": "ls"}})
    update(session, {"sessionUpdate": "tool_call_update", "toolCallId": "call-old", "status": "completed",
                     "content": [{"type": "content", "content": {"type": "text", "text": "README.md"}}]})
    update(session, {"sessionUpdate": "usage_update", "used": 1, "size": 2,
                     "cost": {"amount": 0.25, "currency": "USD"}})
    typed(session, "and then?")
    chunk(session, "replayed history")


def list_sessions(request_id, params):
    """The conversations of the folder asked about, newest first, a page at a time."""
    cwd = params.get("cwd") or os.getcwd()
    if not os.path.isdir(cwd):
        return send({"id": request_id, "error": {"code": -32602, "message": "no such directory"}})
    if params.get("cursor") == "2":
        old = {"sessionId": "acp-old", "cwd": cwd, "title": "earlier work", "updatedAt": "2026-12-01T09:30:00Z"}
        return send({"id": request_id, "result": {"sessions": [old]}})
    now = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    opened = [{"sessionId": "acp-1", "cwd": cwd, "updatedAt": now}] if state["opened"] == cwd else []
    send({"id": request_id, "result": {"sessions": opened, "nextCursor": "2"}})


def open_session(request_id, method, params):
    state["servers"] = [describe(server) for server in params.get("mcpServers", [])]
    state["given"] = params.get("mcpServers", [])
    if method == "session/new":
        if not os.path.isdir(params["cwd"]):
            return send({"id": request_id, "error": {"code": -32602, "message": "no such directory"}})
        state["opened"] = params["cwd"]
        options = cursor_options() if CURSOR else [
            {"id": "model", "currentValue": "fake/default"}] + EFFORT + MODE
        return send({"id": request_id, "result": {"sessionId": "acp-1", "configOptions": options}})
    while REOPEN_WHEN and not os.path.exists(REOPEN_WHEN):
        time.sleep(0.01)
    if method == "session/load":
        # A real agent replays the conversation before it answers.
        replay(params["sessionId"])
    send({"id": request_id, "result": {}})
    if method == "session/resume" and os.environ.get("FAKE_ACP_RESUME_NOTICE") == "1":
        chunk(params["sessionId"], "Warning: resuming with another model. ")


for line in sys.stdin:
    if TOLD:
        with open(TOLD, "a") as told:
            told.write(line)
    message = json.loads(line)
    method, request_id = message.get("method"), message.get("id")
    params = message.get("params", {})
    if method == "initialize":
        asked = params.get("clientCapabilities", {})
        # As Codex and OpenCode read what a client asks for.
        state["subagents"] = isinstance(asked.get("subagents"), dict)
        state["child_updates"] = asked.get("_meta", {}).get("opencode/child-session-updates") is True
        # As Cursor reads them: only from `_meta`.
        state["picker"] = asked.get("_meta", {}).get("parameterizedModelPicker") is True
        state["cursor_subagents"] = asked.get("_meta", {}).get("subagents") is True
        capabilities = {"loadSession": True} if LOAD_ONLY else {"sessionCapabilities": {"resume": {}}}
        if LIST:
            capabilities.setdefault("sessionCapabilities", {})["list"] = {}
        if os.environ.get("FAKE_ACP_NO_HTTP") != "1":
            capabilities["mcpCapabilities"] = {"http": True}
        send({"id": request_id, "result": {"protocolVersion": 1, "agentCapabilities": capabilities}})
    elif method in ("session/new", "session/load", "session/resume"):
        open_session(request_id, method, params)
    elif method == "session/list" and LIST:
        list_sessions(request_id, params)
    elif method == "session/set_config_option":
        set_option(request_id, params)
    elif method == "session/prompt":
        on_prompt(request_id, params)
    elif method == "session/cancel" and params.get("sessionId") == CHILD:
        # Cancelling a sub-agent's session stops what it does, and not its starter's turn.
        if state["child"] == "slow":
            subagent_update("acp-1", {"state": {"state": "idle", "stopReason": "cancelled"}})
            state["child"] = None
            chunk("acp-1", "The helper was stopped.")
            finish()
    elif method == "session/cancel":
        usage = WARM_USAGE if state.pop("usage_on_cancel", False) else None
        finish("cancelled", usage=usage)
    elif method is None and request_id in state["plan_ids"]:
        state["plan_ids"].remove(request_id)
        plan_answered(message["result"])
    elif method is None and request_id == state["permission_id"] and state["grok"] == "spawn":
        grok_spawn_answered(message["result"])
    elif method is None and request_id == state["permission_id"] and state["grok"] == "child":
        grok_child_answered(message["result"])
    elif method is None and request_id == state["permission_id"] and state["child"] == "asking":
        child_answered(message["result"])
    elif method is None and request_id == state["permission_id"]:
        on_permission_answer(message["result"])
    elif method is None and request_id in state.get("detail_requests", {}):
        detail_answered(request_id, message["result"])
    elif method is not None and request_id is not None:
        send({"id": request_id, "error": {"code": -32601, "message": "Method not found: " + method}})

# Its input has closed, which asks it to go. An agent that does not take the hint carries on.
while STAY:
    with open(STAY, "a") as beat:
        beat.write(".")
    time.sleep(0.05)
