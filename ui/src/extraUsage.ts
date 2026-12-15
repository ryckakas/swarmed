// The account's extra usage: what is spent beyond the plan's limits this billing period,
// billed at API prices up to a monthly cap the user sets. Claude Code is asked for it when a
// session starts and whenever a turn runs on it; other agents have nothing like it. Each account
// has its own: what any Claude Code session on an account heard last is what every one on it
// shows (`usageOf` in `accounts.ts`).

import type { AccountUsage, ExtraUsageHeard } from "./api/types";
import { accountWindows, type LimitWindow, limitLevel } from "./rateLimit";

/** What extra usage stood at when Claude Code was last asked. */
export type ExtraUsage = ExtraUsageHeard;

/**
 * Whether turns run on extra usage, billed, at `now` (seconds since 1970): so the latest report
 * after a turn said, the limit it was about has not reset since, and no limits Claude Code was
 * asked for since say otherwise. Only a turn sends a report, so after a window resets the
 * report still says billed; the limits asked for then, from the coins, show every window back
 * within, and that is what holds until the next turn.
 */
export function onExtraUsageNow(usage: AccountUsage | null, now: number): boolean {
    const billed = usage?.billed;
    if (!billed?.on || (billed.resets_at !== null && billed.resets_at <= now)) {
        return false;
    }
    const askedSince = accountWindows(usage, now).filter(
        (window) => window.asked && window.heardAt >= billed.heard_at,
    );
    // After a turn extra usage paid for, an answer's 100% is the limit still reached.
    const stillUsedUp = (window: LimitWindow) =>
        window.used >= 1 || limitLevel(window) === "reached";
    return askedSince.length === 0 || askedSince.some(stillUsedUp);
}

/**
 * Whether extra usage can pay past a limit reached, at `now`: as the newest word on it said
 * (Claude Code's report after a turn, or the extra usage asked for), else as long as a turn it
 * paid for said. A limit reached while it can goes on billed; while it cannot, requests stop.
 */
export function extraCanPay(usage: AccountUsage | null, now: number): boolean {
    return usage?.pays?.can ?? onExtraUsageNow(usage, now);
}

/** An amount in minor units, as money in its currency: 3871 cents of euros is €38.71. */
export function money(minor: number, currency: string, decimals: number): string {
    const amount = minor / 10 ** decimals;
    try {
        return new Intl.NumberFormat(undefined, {
            style: "currency",
            currency,
            minimumFractionDigits: decimals,
            maximumFractionDigits: decimals,
        }).format(amount);
    } catch {
        // A currency code the platform does not know is still worth showing.
        return `${amount.toFixed(decimals)} ${currency}`;
    }
}

/** How much of the cap is spent, 0 to 100; `null` without a cap. */
export function spentShare(usage: ExtraUsage): number | null {
    if (usage.limit === null || usage.limit === 0) {
        return null;
    }
    return Math.min(100, Math.round((usage.used / usage.limit) * 100));
}
