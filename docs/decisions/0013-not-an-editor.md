# 13. Swarmed is not an editor

[← All decisions](README.md)

**Status:** accepted, 2026-12-11. **From:** the maintainer's rule, written into `AGENTS.md` by
[#840](https://github.com/ryckakas/swarmed/pull/840).

## Context

Other tools for coding agents are editors that agents were added to. And each feature that shows
code raises the question whether it can be changed there too.

## Decision

Agents do the work, and people oversee it. A feature lets agents do what the work needs, or shows
people what runs, what waits and what changed. What someone would change by hand goes to an agent,
or to the editor they already use, which Swarmed opens.

## Rejected

- **Editing files in the window.** It would never replace the editor people have, and would draw the
  work away from agents and the overview of them.

## Consequences

- A file can be read in the window and commented on, line by line, and the comment goes to the agent
  ([#703](https://github.com/ryckakas/swarmed/issues/703)).
- A wish for editing is answered with what lets an agent do it.
