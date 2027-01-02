# 5. An agent trait of our own, with Claude Code over `stream-json`

[← All decisions](README.md)

**Status:** accepted, 2026-11-19. **From:** the first plan, and
[#15](https://github.com/ryckakas/swarmed/pull/15) for other agents.

## Context

Claude Code can be driven over its own line-delimited JSON (`stream-json`) or over the Agent Client
Protocol (ACP) through an adapter. Both were tried before anything was built, and both worked. Other
agents speak ACP.

## Decision

Every agent is behind one trait of Swarmed's own, `AgentBackend`. Claude Code is spoken to over
`stream-json`, by the one module that knows its JSON and passes over what it does not know. Every
other agent is spoken to over ACP.

## Rejected

- **ACP for Claude Code too:** allow rules for one session were not found in it, it does not show
  which MCP servers and skills were loaded, and its adapter is 190 MB that has to keep step with
  Claude Code.
- **The Agent SDK:** it is for TypeScript and Python only.
- **Reading Claude Code's screen in a terminal,** and the wrappers others had written, which were
  out of date.
- **Other models through Claude Code:** it is built for Claude and works with others at best.
- **An agent loop of Swarmed's own.**
- **The `agent-client-protocol` crate:** the part of ACP that a session needs is small, and the
  crate had five major versions in sixteen months.

## Consequences

- `stream-json` is not specified, so a new Claude Code can change it. The one module is where that
  is mended.
- Claude Code can do more here than an ACP agent. What differs is asked as
  [7](0007-strategies-for-what-differs.md) says.
- The rest of the core is tested on a scripted agent, `FakeBackend`.

The rules: [Speaking to agents](../development/agents-and-sessions.md#speaking-to-agents).
