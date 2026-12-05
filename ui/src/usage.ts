// What Swarmed takes up, put into words. Pure, so it can be tested.

import type { Coverage, Usage } from "./api/types";

const UNITS = ["kB", "MB", "GB", "TB"];

/** A size as people say it: 512 B, 3.4 MB, 1.2 GB. */
/** An amount of US dollars: cents for what is small, whole dollars above a hundred. */
export function formatUsd(usd: number): string {
    if (usd > 0 && usd < 0.01) {
        return "under $0.01";
    }
    return usd >= 100 ? `$${Math.round(usd).toLocaleString("en-US")}` : `$${usd.toFixed(2)}`;
}

/**
 * A sum of what turns cost: "not reported" where none of them said what it cost, never a cost
 * of nothing, which only turns that say so add up to.
 */
export function formatCost(usd: number, coverage: Coverage): string {
    return coverage.priced === 0 && coverage.turns > 0 ? "not reported" : formatUsd(usd);
}

/**
 * How many of a sum's turns said what they cost, where only some did: "40 of 52 turns
 * reported a cost". `null` where all did, or none, which `formatCost` says. `turns` is what a
 * turn is called, in lower case.
 */
export function coverageNote(coverage: Coverage, turns: string): string | null {
    const { turns: count, priced } = coverage;
    if (priced === 0 || priced >= count) {
        return null;
    }
    return `${counted(priced)} of ${counted(count)} ${turns} reported a cost`;
}

/** A count as people read it: 1,240. */
export function counted(count: number): string {
    return count.toLocaleString("en-US");
}

export function formatBytes(bytes: number): string {
    let value = bytes;
    let unit = "B";
    for (const next of UNITS) {
        if (value < 1000) {
            break;
        }
        value /= 1000;
        unit = next;
    }
    if (unit === "B") {
        return `${bytes} B`;
    }
    return `${value >= 100 ? Math.round(value) : value.toFixed(1)} ${unit}`;
}

/**
 * Everything Swarmed keeps on disk: its database, the notes, the sessions' images, the turns'
 * checkpoints, the tasks' browsers, the built-in repolore's folder, every measured worktree,
 * and what is left of removed ones.
 */
export function totalBytes(usage: Usage): number {
    const worktrees = worktreeBytes(usage.worktrees);
    const kept =
        usage.database_bytes +
        usage.notes_bytes +
        usage.images_bytes +
        usage.checkpoints_bytes +
        usage.browsers_bytes +
        usage.repolore_bytes;
    return kept + worktrees + usage.removed_bytes;
}

/** A worktree as the usage lists it. */
type Worktree = Usage["worktrees"][number];

/** What the worktrees that were measured take up together. */
export function worktreeBytes(worktrees: Worktree[]): number {
    return worktrees.reduce((sum, worktree) => sum + (worktree.bytes ?? 0), 0);
}

/**
 * The worktrees as the figures show them: those of tasks not put away, the first `listed` of
 * them one by one and the rest summed up; and those of tasks put away, apart, so that what
 * they take is seen beside the clean-up that removes them.
 */
export function worktreeGroups(worktrees: Worktree[], listed: number) {
    const working = worktrees.filter((worktree) => !worktree.put_away);
    return {
        listed: working.slice(0, listed),
        rest: working.slice(listed),
        putAway: worktrees.filter((worktree) => worktree.put_away),
    };
}

/**
 * How many worktrees there are, and how many of them could not be measured in time and so are
 * not in a total of them: what a line summing them up says beside its name.
 */
export function worktreeCount(
    worktrees: Worktree[],
    terms: { worktree: string; worktrees: string },
): string {
    const count = `${worktrees.length} ${worktrees.length === 1 ? terms.worktree : terms.worktrees}`;
    const missing = worktrees.filter((worktree) => worktree.bytes === null).length;
    const uncounted = missing > 0 ? ` (${missing} not measured, so not counted)` : "";
    return `${count}${uncounted}`;
}

/** What the line summing up the worktrees of tasks put away says: their count, and where they go. */
export function putAwayDetail(
    worktrees: Worktree[],
    terms: { worktree: string; worktrees: string },
): string {
    return `${worktreeCount(worktrees, terms)}, removed under Clean up below`;
}

/** Processor use as a share of one core: 0.4%, 12%, 180%. */
export function formatCpu(percent: number): string {
    return `${percent < 10 ? percent.toFixed(1) : Math.round(percent)}%`;
}
