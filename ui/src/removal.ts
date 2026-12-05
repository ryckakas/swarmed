/**
 * What the core says when another Swarmed on the same data, such as the command line, runs the
 * agent of a session it was asked about (`Error::RunsElsewhere`).
 */
const RUNS_ELSEWHERE = "runs in another Swarmed";

/**
 * What the core says of a session or task a pin keeps (`Error::SessionPinned`,
 * `Error::TaskPinned`; `pinned.rs`).
 */
const PINNED = "is pinned: unpin it first";

/**
 * Whether removing anyway can get past what stopped a removal. It can for unsaved work, which
 * it discards; not for an agent another Swarmed runs in the worktree, which only that one can
 * stop, nor for a pin, which keeps it however it is asked: one set elsewhere since the window
 * last heard (`pinned.ts`).
 */
export function anywayHelps(problem: string): boolean {
    return !(problem.includes(RUNS_ELSEWHERE) || problem.includes(PINNED));
}

/**
 * What the core says of a task's setup that removing the task stopped (`Error::SetupStopped`):
 * no failure, since the task was removed on purpose.
 */
const REMOVED_WHILE_SET_UP = "because its task was removed";

/** Whether `problem` only says that the task being set up was removed meanwhile. */
export function removedWhileSetUp(problem: unknown): boolean {
    return String(problem).includes(REMOVED_WHILE_SET_UP);
}

/** What the removal dialog says of what stopped the last attempt. */
export function refusalSaid(problem: string): string {
    return anywayHelps(problem)
        ? `Not removed: ${problem}. Removing anyway discards that work.`
        : `Not removed: ${problem}.`;
}
