// What a clean-up lists and deletes, put into words, and which of it is ticked. Pure, so it
// can be tested.

import type { Cleaned, CleanupItem, CleanupKind } from "./api/types";
import { formatBytes } from "./usage";
import { capitalized, type Words } from "./wording";

/** Every kind, in the order the settings list them. */
export const CLEANUP_KINDS: CleanupKind[] = [
    "put_away",
    "removed",
    "branches",
    "stale",
    "snapshots",
    "checkpoints",
    "browsers",
];

/** How a kind is named in its line, and in the dialog that asks before deleting it. */
export interface KindWording {
    label: string;
    detail: string;
    /** The dialog's heading. */
    title: string;
    /** What the dialog says deleting them means. */
    what: string;
}

const FOR_GOOD = "Deleting cannot be undone.";

/** A kind's line and dialog, in the style's words. */
export function kindWording(kind: CleanupKind, words: Words): KindWording {
    const { task, tasks, worktree, worktrees, branch, branches } = words.terms;
    switch (kind) {
        case "put_away":
            return {
                label: `Put away ${tasks}`,
                detail: `removed with their ${worktrees} and ${branches}`,
                title: `Remove put away ${tasks}?`,
                what: `Each is removed as Remove… does with its ${branch}: its ${worktree}, its browser, its checkpoints, its sessions and your notes on it go. Its ${branch} goes too, unless commits on it are found nowhere else; a copy on a remote always stays. One with uncommitted changes is listed apart, and goes only if you tick it. ${FOR_GOOD}`,
            };
        case "removed":
            return {
                label: `Removed ${worktrees}`,
                detail: "not deleted yet, or that could not be",
                title: `Delete removed ${worktrees}?`,
                what: `These are what was left of ${tasks} you removed. ${FOR_GOOD}`,
            };
        case "branches":
            return {
                label: `${capitalized(branches)} of removed ${tasks}`,
                detail: `kept when their ${tasks} were removed`,
                title: `Delete ${branches} of removed ${tasks}?`,
                what: `Swarmed made these for ${tasks} you removed. They are deleted here, with git branch -D; a copy on a remote stays. ${FOR_GOOD}`,
            };
        case "stale":
            return {
                label: `Stale ${worktrees}`,
                detail: `that no ${task} owns`,
                title: `Delete stale ${worktrees}?`,
                what: `Folders beside your ${worktrees} that no ${task} owns, and git's records of ${worktrees} whose folder is gone. ${capitalized(branches)} stay as they are. ${FOR_GOOD}`,
            };
        case "snapshots":
            return {
                label: words.snapshots,
                detail: `what new ${tasks} start from`,
                title: `Forget ${words.snapshots.toLowerCase()}?`,
                what: `Without one, a new ${task}'s setup does all the work again, and the first one set up well is kept in its place. Sizes count what may be shared with the ${worktrees} started from them, so less may be freed.`,
            };
        case "checkpoints":
            return {
                label: `Checkpoints of removed ${tasks}`,
                detail: "what their turns changed",
                title: `Delete checkpoints of removed ${tasks}?`,
                what: `Swarmed kept these to show what each turn changed. Their ${tasks} are gone, so nothing shows them any more. ${FOR_GOOD}`,
            };
        case "browsers":
            return {
                label: `Browsers of removed ${tasks}`,
                detail: "what was signed in to there",
                title: `Delete the browsers of removed ${tasks}?`,
                what: `Each held the cookies, logins and downloads of a ${task}'s own Chrome. Their ${tasks} are gone, so nothing opens them any more. ${FOR_GOOD}`,
            };
    }
}

/** What a kind's line says of it: how many, and their size where they are on disk. */
export function kindSummary(items: CleanupItem[]): string {
    if (items.length === 0) {
        return "None";
    }
    const sizes = items.flatMap((item) => (item.bytes === null ? [] : [item.bytes]));
    if (sizes.length === 0) {
        return `${items.length}`;
    }
    return `${items.length}, ${formatBytes(sizes.reduce((sum, bytes) => sum + bytes, 0))}`;
}

/** What is ticked when the dialog opens: everything that loses no work. */
export function initialTicks(items: CleanupItem[]): string[] {
    return items.filter((item) => !item.at_risk).map((item) => item.key);
}

/** The ticks with `key` ticked, or unticked if it was. */
export function toggledTick(ticks: string[], key: string): string[] {
    return ticks.includes(key) ? ticks.filter((one) => one !== key) : [...ticks, key];
}

/** The keys of what is listed and ticked, in the list's order: what deleting is asked for. */
export function tickedKeys(items: CleanupItem[], ticks: string[]): string[] {
    return items.filter((item) => ticks.includes(item.key)).map((item) => item.key);
}

/** Those of the keys asked for that the list showed as losing work, which the core is told. */
export function shownAtRisk(items: CleanupItem[], keys: string[]): string[] {
    return items.filter((item) => item.at_risk && keys.includes(item.key)).map((item) => item.key);
}

/** What the dialog's button says: tasks put away are removed, the rest deleted. */
export function deleteLabel(kind: CleanupKind, count: number, busy: boolean): string {
    const [verb, doing] = kind === "put_away" ? ["Remove", "Removing…"] : ["Delete", "Deleting…"];
    if (busy) {
        return doing;
    }
    return count === 0 ? verb : `${verb} ${count}`;
}

/**
 * What could not be deleted, each with why, and what did not go as set up on the way; `null`
 * when everything asked for went as it should.
 */
export function keptNote(cleaned: Cleaned): string | null {
    const each = cleaned.kept.map((kept) => `${kept.name} (${kept.reason})`);
    const said = [
        each.length > 0 ? `Not deleted: ${each.join("; ")}.` : null,
        cleaned.notes.length > 0
            ? `Not everything went as set up: ${cleaned.notes.join("; ")}.`
            : null,
    ];
    const lines = said.filter((line) => line !== null);
    return lines.length === 0 ? null : lines.join(" ");
}

/**
 * The tasks a clean-up removed, by repository and name, so that what the window keeps of them
 * is forgotten: only tasks put away are, of what was listed and deleted.
 */
export function removedTasks(
    kind: CleanupKind,
    items: CleanupItem[],
    cleaned: Cleaned,
): { project: string; task: string }[] {
    if (kind !== "put_away") {
        return [];
    }
    return items.flatMap((item) =>
        item.task !== null && cleaned.deleted.includes(item.key)
            ? [{ project: item.project, task: item.task }]
            : [],
    );
}

/** What an item is called in the dialog's list. */
export function itemTitle(kind: CleanupKind, item: CleanupItem): string {
    switch (kind) {
        case "put_away":
        case "removed":
            return `${item.project} / ${item.task ?? item.name}`;
        case "snapshots":
            return `${item.project} / ${item.name}`;
        case "checkpoints":
            return item.task === null ? item.name : `${item.project} / ${item.task}`;
        default:
            return item.name;
    }
}

/** What is said under an item: why it is there, since when, and its size. */
export function itemDetail(kind: CleanupKind, item: CleanupItem, now: number): string {
    const since = item.since === null ? null : `${SINCE[kind]} ${age(item.since, now)}`;
    const size = item.bytes === null ? null : formatBytes(item.bytes);
    const parts = [origin(kind, item), item.reason, since, size];
    return parts.filter((part) => part !== null).join(" · ");
}

/** What `since` means for each kind. */
const SINCE: Record<CleanupKind, string> = {
    put_away: "done",
    removed: "removed",
    branches: "removed",
    stale: "changed",
    snapshots: "taken",
    checkpoints: "changed",
    browsers: "changed",
};

/** The task an item was, or was taken from. */
function origin(kind: CleanupKind, item: CleanupItem): string | null {
    // Those named by their task in their title say it there.
    const named: CleanupKind[] = ["put_away", "removed", "checkpoints", "browsers"];
    if (item.task === null || named.includes(kind)) {
        return null;
    }
    return kind === "snapshots" ? `from ${item.task}` : `of ${item.task}`;
}

const DAY = 86_400;

/** How long ago a moment was, in seconds since 1970, as people say it. */
export function age(since: number, now: number): string {
    const days = Math.floor(Math.max(0, now - since) / DAY);
    if (days === 0) {
        return "today";
    }
    if (days === 1) {
        return "yesterday";
    }
    const [count, unit] = ageIn(days);
    return `${count} ${unit}${count === 1 ? "" : "s"} ago`;
}

/** A number of days, in the largest unit that keeps it more than one. */
function ageIn(days: number): [number, string] {
    if (days < 14) {
        return [days, "day"];
    }
    if (days < 60) {
        return [Math.floor(days / 7), "week"];
    }
    if (days < 730) {
        return [Math.floor(days / 30), "month"];
    }
    return [Math.floor(days / 365), "year"];
}
