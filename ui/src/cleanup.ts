// What a clean-up lists and deletes, put into words, and which of it is ticked. Pure, so it
// can be tested.

import type { Cleaned, Cleanup, CleanupItem, CleanupKind, CleanupRun } from "./api/types";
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
    "devices",
    "schedule_images",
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
                label: `Put-away ${tasks}`,
                detail: `removed with their ${worktrees} and ${branches}`,
                title: `Remove put-away ${tasks}?`,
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
                detail: `what their ${words.turns.toLowerCase()} changed`,
                title: `Delete checkpoints of removed ${tasks}?`,
                what: `Swarmed kept these to show what each turn changed. Their ${tasks} are gone, so nothing shows them any more. ${FOR_GOOD}`,
            };
        case "browsers":
            return {
                label: `Browsers of removed ${tasks}`,
                detail: "what was signed in to there",
                title: `Delete the browsers of removed ${tasks}?`,
                what: `Each held the cookies, logins, downloads and cache of a ${task}'s own Chrome. Their ${tasks} are gone, so nothing opens them any more. ${FOR_GOOD}`,
            };
        case "devices":
            return {
                label: `Devices of removed ${tasks}`,
                detail: "their simulators and emulators",
                title: `Delete the devices of removed ${tasks}?`,
                what: `Each is a ${task}'s own iOS Simulator or Android virtual device, with the apps and data installed on it. Their ${tasks} are gone, so nothing starts them any more; one still running is stopped first. ${FOR_GOOD}`,
            };
        case "schedule_images":
            return {
                label: "Pasted images of schedules that are gone",
                detail: `kept for new ${tasks} never started`,
                title: "Delete pasted images of schedules that are gone?",
                what: `Swarmed kept these to go with the first message of a new ${task} a schedule was to start. Their schedules are gone, so nothing sends them any more. ${FOR_GOOD}`,
            };
    }
}

/** The size of the items that are on disk and were measured; `null` where none was. */
function sizeOfAll(items: CleanupItem[]): number | null {
    const sizes = items.flatMap((item) => (item.bytes === null ? [] : [item.bytes]));
    return sizes.length > 0 ? sizes.reduce((sum, bytes) => sum + bytes, 0) : null;
}

/**
 * What a kind's card says of it: how many ("None" for none), their size where they are on disk
 * (`null` where not), and how many of those could not be measured in time, which the size
 * leaves out and the card says beside what the kind is.
 */
export function kindFigures(items: CleanupItem[]): {
    count: string;
    size: string | null;
    unmeasured: string | null;
} {
    const size = sizeOfAll(items);
    const unmeasured = items.filter((item) => item.unmeasured).length;
    return {
        count: items.length === 0 ? "None" : String(items.length),
        size: size === null ? null : formatBytes(size),
        unmeasured: unmeasured > 0 ? `${unmeasured} not measured` : null,
    };
}

/** A kind's figures on one line, as its dialog's head says them: "2 · 1.4 GB", or "3". */
export function kindFiguresSaid(items: CleanupItem[]): string {
    const { count, size } = kindFigures(items);
    return size === null ? count : `${count} · ${size}`;
}

/**
 * How much a clean-up of every kind could free at most: the measured items' sizes added up.
 * Snapshots may share some of it with worktrees, so it is an upper bound.
 */
export function cleanableBytes(cleanup: Cleanup): number {
    return CLEANUP_KINDS.reduce((sum, kind) => sum + (sizeOfAll(cleanup[kind]) ?? 0), 0);
}

/**
 * The listing as the clean-up `run` leaves it: its kind's items less those it deleted, as it
 * deletes each; what it kept stays, and so does every other kind. The run is one the view
 * follows (`follows`), never an older one: a key can come back after it, such as a branch made
 * again under the same name.
 */
export function cleanupLeft(cleanup: Cleanup, run: CleanupRun | null): Cleanup {
    if (run === null || run.cleaned.deleted.length === 0) {
        return cleanup;
    }
    const { deleted } = run.cleaned;
    const left = cleanup[run.kind].filter((item) => !deleted.includes(item.key));
    return { ...cleanup, [run.kind]: left };
}

/**
 * The listing a view holds once a clean-up it followed ended: less what that deleted, for good.
 * What is shown is the held listing less what the run under way deletes (`cleanupLeft`), and
 * listing again can take minutes: without this, the next run, which the view then follows
 * instead, would bring back everything the one before it deleted.
 */
export function listingAfter(held: Cleanup | null, ended: CleanupRun): Cleanup | null {
    return held === null ? null : cleanupLeft(held, ended);
}

/** What is ticked when the dialog opens: everything that loses no work. */
export function initialTicks(items: CleanupItem[]): string[] {
    return items.filter((item) => !item.at_risk).map((item) => item.key);
}

/** The ticks with `key` ticked, or unticked if it was. */
export function toggledTick(ticks: string[], key: string): string[] {
    return ticks.includes(key) ? ticks.filter((one) => one !== key) : [...ticks, key];
}

/**
 * The ticks once a clean-up has ended: without what it deleted or kept, so that nothing it
 * tried is asked for again until it is ticked again.
 */
export function ticksAfter(ticks: string[], cleaned: Cleaned): string[] {
    const tried = [...cleaned.deleted, ...cleaned.kept.map((kept) => kept.key)];
    return ticks.filter((key) => !tried.includes(key));
}

/** The keys of what is listed and ticked, in the list's order: what deleting is asked for. */
export function tickedKeys(items: CleanupItem[], ticks: string[]): string[] {
    return items.filter((item) => ticks.includes(item.key)).map((item) => item.key);
}

/** Those of the keys asked for that the list showed as losing work, which the core is told. */
export function shownAtRisk(items: CleanupItem[], keys: string[]): string[] {
    return items.filter((item) => item.at_risk && keys.includes(item.key)).map((item) => item.key);
}

/** How a kind's clean-up is said: tasks put away are removed, the rest deleted. */
function verbs(kind: CleanupKind): { verb: string; doing: string; done: string } {
    return kind === "put_away"
        ? { verb: "Remove", doing: "Removing", done: "removed" }
        : { verb: "Delete", doing: "Deleting", done: "deleted" };
}

/**
 * A kind's button in the settings: "Clean up…", waiting while there is nothing to clean up; or
 * while that kind's clean-up runs, "Deleting…" ("Removing…" for tasks put away), which still
 * opens the dialog that follows it item by item. `verb` starts its name for a screen reader.
 */
export function kindButton(
    kind: CleanupKind,
    count: number,
    run: CleanupRun | null,
): { text: string; verb: string; disabled: boolean; running: boolean } {
    if (run !== null && run.kind === kind && !run.ended) {
        const text = deleteLabel(kind, count, true);
        return { text, verb: verbs(kind).doing, disabled: false, running: true };
    }
    return { text: "Clean up…", verb: "Clean up", disabled: count === 0, running: false };
}

/** The clean-up a kind's row says how it goes or went: its own, the last one, if any. */
export function runOfKind(run: CleanupRun | null, kind: CleanupKind): CleanupRun | null {
    return run !== null && run.kind === kind ? run : null;
}

/** What the dialog says once nothing of its kind is left to clean up. */
export function noneLeftSaid(kind: CleanupKind): string {
    return `None left to ${verbs(kind).verb.toLowerCase()}.`;
}

/** What the dialog's button says. */
export function deleteLabel(kind: CleanupKind, count: number, busy: boolean): string {
    const { verb, doing } = verbs(kind);
    if (busy) {
        return `${doing}…`;
    }
    return count === 0 ? verb : `${verb} ${count}`;
}

/**
 * Of two words on how a clean-up stands, the later: one heard as it went, and one the core
 * answered when asked, which can arrive after an event published later. A later run wins;
 * of one run, the one further on, and the one heard last when neither is.
 */
export function laterRun(known: CleanupRun | null, heard: CleanupRun | null): CleanupRun | null {
    if (heard === null || known === null) {
        return heard ?? known;
    }
    if (heard.began !== known.began) {
        return heard.began > known.began ? heard : known;
    }
    const [now, then] = [stage(heard), stage(known)];
    const further = now.findIndex((step, index) => step !== then[index]);
    return further === -1 || (now[further] ?? 0) > (then[further] ?? 0) ? heard : known;
}

/** How far a run is, step by step, in the order it goes through them. */
function stage(run: CleanupRun): number[] {
    return [
        run.ended ? 1 : 0,
        run.finished,
        run.current === null ? 0 : 1,
        run.total,
        run.cleaned.kept.length,
    ];
}

/**
 * The run to show for a clean-up that was asked for and refused with `why`: the core's own
 * word on it (`now`) where that says more, as one under way or one that began since it was
 * asked does, or else one that did not begin, saying why.
 */
export function refusedRun(
    kind: CleanupKind,
    asked: number,
    why: string,
    now: CleanupRun | null,
): CleanupRun {
    if (now !== null && (!now.ended || now.began >= asked)) {
        return now;
    }
    return {
        kind,
        began: asked,
        total: 0,
        finished: 0,
        current: null,
        cleaned: { deleted: [], kept: [], notes: [] },
        ended: true,
        failed: why,
    };
}

/** What is said of a clean-up as it goes, or once it ended. */
export interface RunSaid {
    /** One line: what it does and how far it is, or how it ended. */
    line: string;
    /** What it deletes now, or what did not go as asked; `null` for nothing to add. */
    detail: string | null;
    /** How far along it is, from 0 to 1; `null` while that is not known yet. */
    share: number | null;
    /** Whether it ended with something not done as asked. */
    problem: boolean;
}

/** How a clean-up stands, in words: `items` are its kind's as listed, to name what it is on. */
export function runSaid(run: CleanupRun, items: CleanupItem[], words: Words): RunSaid {
    const what = lowered(kindWording(run.kind, words).label);
    const { doing, done } = verbs(run.kind);
    if (!run.ended) {
        return runningSaid(run, items, `${doing} ${what}`);
    }
    const deleted = run.cleaned.deleted.length;
    const out = deleted === run.total ? `${deleted}` : `${deleted} of ${run.total}`;
    const line =
        run.failed !== null && run.total === 0
            ? `The clean-up of ${what} did not go ahead.`
            : `Last clean-up of ${what}: ${out} ${done}.`;
    const detail = runProblem(run);
    return { line, detail, share: null, problem: detail !== null };
}

/**
 * What a clean-up that ended did not do as asked, in words: why it did not go ahead or
 * stopped short, and what it did not delete, with why; `null` when it did everything.
 */
export function runProblem(run: CleanupRun): string | null {
    const kept = keptNote(run.cleaned);
    if (run.failed === null) {
        return kept;
    }
    const why =
        run.total === 0 ? capitalized(run.failed) : `It stopped before it was done: ${run.failed}`;
    return [`${why}.`, kept].filter((line) => line !== null).join(" ");
}

/**
 * Whether a view shown at `shown` follows the clean-up `run`, of whatever kind: one under way,
 * one begun since, or the one it saw running, which began at `seen`. Not one that had ended
 * before it was shown, which what it lists was read after.
 */
export function follows(run: CleanupRun, shown: number, seen: number | null): boolean {
    return !run.ended || run.began >= shown || run.began === seen;
}

/** The clean-up of `kind` a dialog opened at `opened` follows (`follows`); `null` for any other. */
export function followedRun(
    run: CleanupRun | null,
    kind: CleanupKind,
    opened: number,
    seen: number | null,
): CleanupRun | null {
    return run !== null && run.kind === kind && follows(run, opened, seen) ? run : null;
}

/** A clean-up under way: how far it is, and what it deletes now. */
function runningSaid(run: CleanupRun, items: CleanupItem[], doing: string): RunSaid {
    if (run.total === 0) {
        return { line: `${doing}: listing them again…`, detail: null, share: null, problem: false };
    }
    const line = `${doing}: ${run.finished} of ${run.total} done`;
    const current = run.current === null ? null : itemName(run.kind, items, run.current);
    return {
        line,
        detail: current === null ? null : `Now ${current}`,
        share: run.finished / run.total,
        problem: false,
    };
}

/** What the item `key` names is called, as listed; its key once it is no longer listed. */
function itemName(kind: CleanupKind, items: CleanupItem[], key: string): string {
    const item = items.find((one) => one.key === key);
    return item === undefined ? key : itemTitle(kind, item);
}

/** `text` with its first letter in lower case. */
function lowered(text: string): string {
    return text.charAt(0).toLowerCase() + text.slice(1);
}

/**
 * Where an item is in the clean-up of its kind: being deleted now, or kept with why; `null`
 * when the run is of another kind, or has not come to it. What it deleted is no longer listed
 * (`cleanupLeft`), so it is never asked about.
 */
export function itemProgress(
    run: CleanupRun | null,
    kind: CleanupKind,
    key: string,
): string | null {
    if (run === null || run.kind !== kind) {
        return null;
    }
    const { doing, done } = verbs(kind);
    if (run.current === key) {
        return `${doing}…`;
    }
    const kept = run.cleaned.kept.find((one) => one.key === key);
    return kept === undefined ? null : `Not ${done}: ${kept.reason}`;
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
        case "devices":
            return item.task === null ? item.name : `${item.project} / ${item.task}`;
        default:
            return item.name;
    }
}

/** What is said under an item: whose it was, why it is there and since when. */
export function itemDetail(kind: CleanupKind, item: CleanupItem, now: number): string {
    const since = item.since === null ? null : `${SINCE[kind]} ${age(item.since, now)}`;
    const parts = [origin(kind, item), item.reason, since];
    return parts.filter((part) => part !== null).join(" · ");
}

/**
 * An item's size, at the end of its row: "640 MB", "not measured" where it could not be in
 * time, and `null` for what is not on disk, such as a branch.
 */
export function itemSize(item: CleanupItem): string | null {
    if (item.unmeasured) {
        return "not measured";
    }
    return item.bytes === null ? null : formatBytes(item.bytes);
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
    devices: "changed",
    schedule_images: "kept",
};

/** The task an item was, or was taken from. */
function origin(kind: CleanupKind, item: CleanupItem): string | null {
    // Those named by their task in their title say it there.
    const named: CleanupKind[] = ["put_away", "removed", "checkpoints", "browsers", "devices"];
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

/**
 * How long it has been since a moment, in seconds since 1970, in a few letters for a row: "now",
 * "20 min", "2h", then in the units `age` says it in, "3 days".
 */
export function shortAge(since: number, now: number): string {
    const minutes = Math.floor(Math.max(0, now - since) / 60);
    if (minutes < 1) {
        return "now";
    }
    if (minutes < 60) {
        return `${minutes} min`;
    }
    if (minutes < 24 * 60) {
        return `${Math.floor(minutes / 60)}h`;
    }
    const [count, unit] = ageIn(Math.floor(minutes / (24 * 60)));
    return `${count} ${unit}${count === 1 ? "" : "s"}`;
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
