import { useEffect, useState } from "react";
import type { AccountUsage } from "./api/types";
import { CLAUDE } from "./claude";
import { untilNextReset } from "./rateLimit";
import { useStore } from "./store";

/**
 * The figures last heard for `agent`; `null` while they are unread or it has no reader. Whether
 * it has one is the agent's to say (`useUsageShown`), not the figures'.
 */
export function cachedUsage(
    usages: Record<string, AccountUsage> | null,
    agent: string,
): AccountUsage | null {
    return usages && Object.hasOwn(usages, agent) ? (usages[agent] ?? null) : null;
}

/**
 * The account's usage for one agent as its reader last heard it, with the time to read it at,
 * in seconds since 1970. It is drawn again when the next window resets, so that a warning goes
 * when its window does. Nothing is asked of the reader for that: it only redraws.
 */
export function useAccountUsage(agent: string = CLAUDE): {
    usage: AccountUsage | null;
    now: number;
} {
    const usage = useStore((state) => cachedUsage(state.accountUsages, agent));
    const [, redraw] = useState(0);
    const now = Date.now() / 1000;
    const wait = untilNextReset(usage, now);
    useEffect(() => {
        if (wait === null) {
            return;
        }
        const timer = setTimeout(() => redraw((count) => count + 1), wait);
        return () => clearTimeout(timer);
    }, [wait]);
    return { usage, now };
}
