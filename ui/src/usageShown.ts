// How an agent's account usage is shown. The core says it once per usage reader
// (`UsageShown`, on the agent): which side of a window is stated, whether there is extra
// usage, and what is said when no figures came. Nothing here or in the components tells
// agents apart for it, so a reader for a further agent is shown without a change here.

import type { AgentInfo, UsageShown, UsageSide } from "./api/types";

/**
 * How agent `id`'s usage is shown; `null` for one whose usage cannot be read, for no agent,
 * and until the agents are read. An agent says it itself, whether or not any figure is heard.
 */
export function usageShownOf(agents: AgentInfo[], id: string | undefined): UsageShown | null {
    return agents.find((agent) => agent.id === id)?.usage ?? null;
}

/** Which side of a window is stated for a reader: what is used, unless it says otherwise. */
export function sideShown(shown: UsageShown | null): UsageSide {
    return shown?.shows ?? "used";
}

/**
 * What the coins say they open: the plan's limits, with the extra usage for a reader that
 * reports it, asked of the agent called `reader`. `usage` and `extraUsage` are the theme's
 * words for them.
 */
export function coinsAbout(
    shown: UsageShown,
    words: { usage: string; extraUsage: string },
    reader: string,
): string {
    const extra = shown.extra ? ` and ${words.extraUsage.toLowerCase()}` : "";
    return `${words.usage}: your plan's limits${extra}, asked of ${reader} as it opens.`;
}

/** What remains of a window `percent` used, said beside it; never less than nothing. */
export function remainingNote(percent: number): string {
    return `${Math.max(0, 100 - percent)}% remaining`;
}
