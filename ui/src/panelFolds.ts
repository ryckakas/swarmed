// Which parts of the task panel are folded to their heading, so that those left open get the room:
// each card above the tabs, and the tabs' own card. The user folds a part for one task, but for
// the actions, which are their repository's and so fold for all its tasks at once. A member's
// commit and pull request are one part wherever they show, in its own panel or in its card of
// its group task's. Kept in the store and remembered on this machine. Pure, so it can be tested.

import type { Project } from "./api/types";
import { stillListed, toggledId, withoutIds } from "./tree";

/** The parts that fold, each with the ids of the tasks it is folded in. */
const TASK_PARTS = ["issue", "home", "member", "publish", "pull", "tabs"] as const;

/**
 * A part of the task panel that folds: the task's issue, the group task a member belongs to, a
 * member's card in its group task's panel, the work to publish, the pull request, the tabs, and
 * the user's actions, by the repository's id in place of a task's.
 */
export type PanelPart = (typeof TASK_PARTS)[number] | "actions";

/** The ids each part is folded for; a part folded nowhere may be left out. */
export type PanelFolds = Partial<Record<PanelPart, number[]>>;

/** Whether `part` is folded for the task, or for the actions the repository, `id`. */
export function partFolded(folds: PanelFolds, part: PanelPart, id: number): boolean {
    return folds[part]?.includes(id) ?? false;
}

/** `folds` with `part` folded for `id` if it was open, or opened if it was folded. */
export function partToggled(folds: PanelFolds, part: PanelPart, id: number): PanelFolds {
    return { ...folds, [part]: toggledId(folds[part] ?? [], id) };
}

/** `folds` with each part's ids as `kept` leaves them; the same folds if it changed none. */
function each(
    folds: PanelFolds,
    parts: readonly PanelPart[],
    kept: (ids: number[]) => number[],
): PanelFolds {
    const changed = parts.flatMap((part): [PanelPart, number[]][] => {
        const ids = folds[part] ?? [];
        const left = kept(ids);
        return left === ids ? [] : [[part, left]];
    });
    return changed.length === 0 ? folds : { ...folds, ...Object.fromEntries(changed) };
}

/** `folds` without anything of the tasks `taskIds`; the same folds if they held nothing. */
export function foldsWithout(folds: PanelFolds, taskIds: number[]): PanelFolds {
    return each(folds, TASK_PARTS, (ids) => withoutIds(ids, taskIds));
}

/**
 * `folds` with only the tasks and repositories still listed in `projects`: what went, here or
 * anywhere else, is forgotten. The same folds if all of them are.
 */
export function foldsListed(folds: PanelFolds, projects: Project[]): PanelFolds {
    const listed = projects.map((project) => project.id);
    const tasks = each(folds, TASK_PARTS, (ids) => stillListed(ids, projects));
    return each(tasks, ["actions"], (ids) =>
        withoutIds(
            ids,
            ids.filter((id) => !listed.includes(id)),
        ),
    );
}

/** The folds as this machine kept them; whatever of them cannot be read is left out. */
export function readPanelFolds(stored: string | null): PanelFolds {
    let read: unknown;
    try {
        read = JSON.parse(stored ?? "{}");
    } catch {
        return {};
    }
    if (typeof read !== "object" || read === null) {
        return {};
    }
    const kept = new Map<string, unknown>(Object.entries(read));
    return Object.fromEntries(
        [...TASK_PARTS, "actions"].flatMap((part) => {
            const ids = kept.get(part);
            return Array.isArray(ids) ? [[part, ids.filter((id) => typeof id === "number")]] : [];
        }),
    );
}
