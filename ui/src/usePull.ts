import { useEffect } from "react";
import { api } from "./api";
import type { Pull, PullFixes, Task } from "./api/types";
import type { CheckReports } from "./checkReports";
import { useStore } from "./store";

/**
 * A task's pull request as the core last read it. The core follows it and says when it
 * changes; nothing here asks GitHub on a timer. Everything that shows the same task shares it.
 */
export function usePull({ id }: Pick<Task, "id">): Pull | null {
    return useStore((state) => state.pulls[id] ?? null);
}

/** Asks for a task's pull request once, when what shows it opens: the task panel. */
export function useReadPullOnce(project: string, { id, name }: Pick<Task, "id" | "name">) {
    const loadPull = useStore((state) => state.loadPull);
    useEffect(() => {
        void loadPull(api, project, name, id);
    }, [project, id, name, loadPull]);
}

/**
 * What a task's failed checks reported, at the head commit of `pull`: asked of the core once
 * what shows it shows a failure not asked about at that commit (the task panel's card), never
 * on a timer. Nothing while nothing was asked at it.
 */
export function useCheckReports(
    project: string,
    { id, name }: Pick<Task, "id" | "name">,
    pull: Pull | null,
): CheckReports | null {
    const kept = useStore((state) => state.checkReports[id]);
    const readCheckReports = useStore((state) => state.readCheckReports);
    useEffect(() => {
        // Asked again once a read ends, which asks only for a failure since.
        if (pull !== null && kept?.reading !== true) {
            void readCheckReports(api, project, name, id, pull);
        }
    }, [project, id, name, pull, kept, readCheckReports]);
    return kept !== undefined && pull !== null && kept.head === pull.head ? kept : null;
}

/**
 * How sending a task's pull request news to its agent by itself stands, for its card while the
 * setting is on, as the store keeps it by task (`pullFixes`): asked once the card shows it, and
 * again when a reading or a change of the pull request is heard for the task (`pullNews`);
 * never on a timer. `undefined` only before the first answer for the task; what was kept stays
 * shown while it is asked again.
 */
export function usePullFixes(
    project: string,
    { id, name }: Pick<Task, "id" | "name">,
): PullFixes | null | undefined {
    const heard = useStore((state) => state.pullNews[id] ?? 0);
    const fixes = useStore((state) => state.pullFixes[id]);
    const readPullFixes = useStore((state) => state.readPullFixes);
    // biome-ignore lint/correctness/useExhaustiveDependencies: asked again as `heard` moves
    useEffect(() => {
        void readPullFixes(api, project, name, id);
    }, [project, name, id, heard, readPullFixes]);
    return fixes;
}
