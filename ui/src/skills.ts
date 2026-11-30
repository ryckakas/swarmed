// Skills as the settings show them. Pure, so it can be tested.

import type { Skill } from "./api/types";
import { agentName } from "./providerIcons";

/** Whose skills are shown, in order, with what each is called and the agent whose mark it gets. */
export const SKILL_ORIGINS: { origin: string; name: string; agent: string; about: string }[] = [
    {
        origin: "claude",
        name: agentName("claude"),
        agent: "claude",
        about: "From ~/.claude/skills. Claude Code has these by itself; other agents are offered the ticked ones.",
    },
    {
        origin: "plugins",
        name: `${agentName("claude")} plugins`,
        agent: "claude",
        about: "From the plugins installed in Claude Code for you, named plugin:skill as Claude Code names them. Other agents are offered the ticked ones.",
    },
    {
        origin: "codex",
        name: agentName("codex"),
        agent: "codex",
        about: "From ~/.codex/skills. Codex has these by itself; other agents are offered the ticked ones.",
    },
    {
        origin: "opencode",
        name: agentName("opencode"),
        agent: "opencode",
        about: "From OpenCode's own configuration folder.",
    },
    {
        origin: "grok",
        name: agentName("grok"),
        agent: "grok",
        about: "From ~/.grok/skills. Grok Build has these by itself; other agents are offered the ticked ones.",
    },
    {
        origin: "cursor",
        name: agentName("cursor"),
        agent: "cursor",
        about: "From ~/.cursor/skills. Cursor has these by itself, and Claude Code's, Codex's, Grok Build's and the shared folder's too; other agents are offered the ticked ones.",
    },
    {
        origin: "agents",
        name: "Shared folder",
        agent: "other",
        about: "From ~/.agents/skills, which Codex, OpenCode, Grok Build and Cursor read by themselves. Claude Code is offered the ticked ones.",
    },
];

/** The skills of one origin. */
export function skillsOf(skills: Skill[], origin: string): Skill[] {
    return skills.filter((skill) => skill.origin === origin);
}

/** How many skills there are, and how many of them are kept back from other agents. */
export function skillCount(skills: Skill[]): string {
    const kept = skills.filter((skill) => !skill.shared).length;
    return kept > 0 ? `${skills.length}, ${kept} kept back` : `${skills.length}`;
}
