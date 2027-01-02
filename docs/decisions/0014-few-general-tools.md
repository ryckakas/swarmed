# 14. Agents get few tools, and general ones

[← All decisions](README.md)

**Status:** accepted, 2026-11-26. **From:** [#324](https://github.com/ryckakas/swarmed/issues/324),
and the `start_task` tool, which drew the line.

## Context

Swarmed gives every agent a tool server. The description of each tool is sent to every agent in
every session, so each one costs all of them something, and makes the right one harder to find.

## Decision

A tool that is there is widened before one is added. What every agent may need, in any repository,
gets a clear tool of its own, as starting a task did. A narrow convenience gets none. What agents
have tools for already is done with those, pointed at the task's browser or device. All
configuration goes through one tool, `configure`.

## Rejected

- **A tool for each command,** such as one to rename a session: it would mend one case. The window
  now notices what any process writes ([10](0010-no-daemon.md)).
- **Starting a task as an option of `spawn_session`:** its name says the same worktree, and an agent
  that found no tool for a task had switched the branch of its own.
- **Tools of Swarmed's own for a browser or a device**
  ([#716](https://github.com/ryckakas/swarmed/issues/716)).

## Consequences

- A gap that an agent runs into is first looked at as a gap in the general mechanism.
- A widened tool has more parameters, so its description has to stay clear.

The rules: [Tools and what they may
do](../development/agents-and-sessions.md#tools-and-what-they-may-do).
