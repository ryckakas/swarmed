// What Swarmed takes up, put into words. Pure, so it can be tested.

import type { Costs, Coverage, LimitWarnings, Usage } from "./api/types";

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

/**
 * How many of a sum's turns said what they cost, under its figure, whether all, some or none
 * did: "11 of 14 molts reported a cost", or that there were none. `turns` is what a turn is
 * called, in lower case.
 */
export function coverageSaid(coverage: Coverage, turns: string): string {
    if (coverage.turns === 0) {
        return `No ${turns} yet`;
    }
    return `${counted(coverage.priced)} of ${counted(coverage.turns)} ${turns} reported a cost`;
}

/** The share of a sum's turns that said what they cost, from 0 to 1: how full its bar is. */
export function coverageShare(coverage: Coverage): number {
    return coverage.turns === 0 ? 0 : Math.min(1, coverage.priced / coverage.turns);
}

/** How many tasks the core lists by cost at most, the most expensive (`LISTED_TASKS`). */
export const LISTED_TASKS = 12;

/**
 * What the line folding the cost by task says: how many and what they cost together, and that
 * these are only the most expensive where the core listed as many as it lists.
 */
export function taskCostsSaid(
    tasks: Costs["tasks"],
    terms: { task: string; tasks: string },
): string {
    const sum = formatUsd(tasks.reduce((all, task) => all + task.usd, 0));
    if (tasks.length >= LISTED_TASKS) {
        return `The ${tasks.length} most expensive ${terms.tasks} · ${sum}`;
    }
    return `${tasks.length} ${tasks.length === 1 ? terms.task : terms.tasks} · ${sum}`;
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
    return ownBytes(usage) + worktreeBytes(usage.worktrees) + usage.removed_bytes;
}

/** What Swarmed keeps in its data directory for itself: everything but the worktrees. */
export function ownBytes(usage: Usage): number {
    return (
        usage.database_bytes +
        usage.notes_bytes +
        usage.images_bytes +
        usage.checkpoints_bytes +
        usage.browsers_bytes +
        usage.repolore_bytes
    );
}

/**
 * The parts of what is on disk, as the bar across On disk draws them: the worktrees measured,
 * what removals left, and Swarmed's own; each with its share of them all, from 0 to 1.
 */
export function diskParts(usage: Usage): { worktrees: number; removed: number; own: number } {
    const total = totalBytes(usage);
    const share = (bytes: number) => (total === 0 ? 0 : bytes / total);
    return {
        worktrees: share(worktreeBytes(usage.worktrees)),
        removed: share(usage.removed_bytes),
        own: share(ownBytes(usage)),
    };
}

/** When the figures on disk were measured, as seen from `now`: "Measured 4 min ago". */
export function measuredSaid(at: number, now: number): string {
    const minutes = Math.floor((now - at) / 60_000);
    if (minutes < 1) {
        return "Measured just now";
    }
    if (minutes < 60) {
        return `Measured ${minutes} min ago`;
    }
    const hours = Math.floor(minutes / 60);
    return hours === 1 ? "Measured an hour ago" : `Measured ${hours} hours ago`;
}

/**
 * Where the usage warnings speak up on the way to a limit, in percent used, as the scale under
 * the choice draws them; a limit that stops requests is always said, and is not among them.
 */
export function warningMarks(level: LimitWarnings): number[] {
    switch (level) {
        case "frequent":
            return [50, 75, 90];
        case "rare":
            return [90];
        case "none":
            return [];
    }
}

/** What the scale of the usage warnings shows, for a screen reader. */
export function warningScaleSaid(level: LimitWarnings, extraUsage: string): string {
    switch (level) {
        case "frequent":
            return `Warns at 50, 75 and 90% used, with ${extraUsage}, and when requests stop`;
        case "rare":
            return "Warns from 90% used, and when requests stop";
        case "none":
            return "Warns only when requests stop";
    }
}

/** A worktree as the usage lists it. */
type Worktree = Usage["worktrees"][number];

/** What the worktrees that were measured take up together. */
export function worktreeBytes(worktrees: Worktree[]): number {
    return worktrees.reduce((sum, worktree) => sum + (worktree.bytes ?? 0), 0);
}

/**
 * The worktrees as the figures show them, largest first as the core lists them: those of tasks
 * not put away, the first `listed` of them one by one and the rest summed up; and those of
 * tasks put away, all of them, summed up apart, so that what they take is seen beside the
 * clean-up that removes them.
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
    const uncounted = missing > 0 ? `, ${missing} not measured, so not counted` : "";
    return `${count}${uncounted}`;
}

/** What the line summing up the worktrees of tasks put away says: their count, and where they go. */
export function putAwayDetail(
    worktrees: Worktree[],
    terms: { worktree: string; worktrees: string },
): string {
    return `${worktreeCount(worktrees, terms)}, removed under Clean up`;
}

/** Processor use as a share of one core: 0.4%, 12%, 180%. */
export function formatCpu(percent: number): string {
    return `${percent < 10 ? percent.toFixed(1) : Math.round(percent)}%`;
}
