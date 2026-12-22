import { describe, expect, it } from "vitest";
import type { Cleanup, CleanupItem, CleanupRun } from "./api/types";
import {
    age,
    CLEANUP_KINDS,
    cleanableBytes,
    cleanupLeft,
    deleteLabel,
    followedRun,
    follows,
    initialTicks,
    itemDetail,
    itemProgress,
    itemSize,
    itemTitle,
    keptNote,
    kindButton,
    kindFigures,
    kindFiguresSaid,
    kindWording,
    laterRun,
    listingAfter,
    noneLeftSaid,
    refusedRun,
    removedTasks,
    runOfKind,
    runProblem,
    runSaid,
    shortAge,
    shownAtRisk,
    tickedKeys,
    ticksAfter,
    toggledTick,
} from "./cleanup";
import { wordsFor } from "./wording";

const NOW = 1_800_000_000;
const DAY = 86_400;

const item = (key: string, extra: Partial<CleanupItem> = {}): CleanupItem => ({
    key,
    project: "shop",
    name: key,
    task: null,
    reason: "no task owns this folder",
    bytes: null,
    since: null,
    at_risk: false,
    unmeasured: false,
    ...extra,
});

describe("kindFigures", () => {
    it("counts the items and adds up the sizes of those on disk", () => {
        expect(kindFigures([])).toEqual({ count: "None", size: null, unmeasured: null });
        expect(kindFigures([item("a"), item("b")])).toEqual({
            count: "2",
            size: null,
            unmeasured: null,
        });
        const sized = [item("a", { bytes: 1_200_000 }), item("b"), item("c", { bytes: 300_000 })];
        expect(kindFigures(sized)).toMatchObject({ count: "3", size: "1.5 MB" });
    });

    it("says how many could not be measured, which the size leaves out", () => {
        const some = [item("a", { bytes: 1_200_000 }), item("b", { unmeasured: true })];
        expect(kindFigures(some)).toEqual({
            count: "2",
            size: "1.2 MB",
            unmeasured: "1 not measured",
        });
    });
});

describe("kindFiguresSaid", () => {
    it("says a kind's count and size on one line, the size only where there is one", () => {
        const sized = [item("a", { bytes: 1_200_000_000 }), item("b", { bytes: 200_000_000 })];
        expect(kindFiguresSaid(sized)).toBe("2 · 1.4 GB");
        expect(kindFiguresSaid([item("a"), item("b"), item("c")])).toBe("3");
    });
});

describe("cleanableBytes", () => {
    it("adds up what every kind could free, of what was measured", () => {
        const none: Cleanup = {
            put_away: [],
            removed: [],
            branches: [],
            stale: [],
            snapshots: [],
            checkpoints: [],
            browsers: [],
            devices: [],
            schedule_images: [],
        };
        expect(cleanableBytes(none)).toBe(0);
        const some = {
            ...none,
            put_away: [item("a", { bytes: 8_000 })],
            branches: [item("b")],
            snapshots: [item("c", { bytes: 600 }), item("d", { unmeasured: true })],
        };
        expect(cleanableBytes(some)).toBe(8_600);
    });
});

describe("ticks", () => {
    const safe = item("safe");
    const risky = item("risky", { at_risk: true });
    const other = item("other");

    it("starts with everything ticked that loses no work, and nothing at risk", () => {
        expect(initialTicks([safe, risky, other])).toEqual(["safe", "other"]);
    });

    it("ticks and unticks one at a time", () => {
        const ticked = toggledTick(["safe"], "risky");
        expect(ticked).toEqual(["safe", "risky"]);
        expect(toggledTick(ticked, "safe")).toEqual(["risky"]);
    });

    it("asks to delete only what is still listed, in the list's order", () => {
        // A tick left over from an item a clean-up took away is not asked for again.
        expect(tickedKeys([safe, risky, other], ["other", "gone", "safe"])).toEqual([
            "safe",
            "other",
        ]);
    });

    it("tells the core which of the keys asked for were shown as losing work", () => {
        expect(shownAtRisk([safe, risky, other], ["safe", "risky"])).toEqual(["risky"]);
        // One shown as losing work and left unticked is not among them.
        expect(shownAtRisk([safe, risky, other], ["safe"])).toEqual([]);
    });

    it("unticks what an ended clean-up tried, deleted or kept, and keeps what it did not", () => {
        const kept = [{ key: "risky", name: "risky", reason: "git would not delete it" }];
        const cleaned = { deleted: ["safe"], kept, notes: ["shop / safe: a note"] };
        expect(ticksAfter(["safe", "risky", "other"], cleaned)).toEqual(["other"]);
        expect(ticksAfter([], cleaned)).toEqual([]);
        expect(ticksAfter(["other"], { deleted: [], kept: [], notes: [] })).toEqual(["other"]);
    });

    it("says how many the button deletes, or removes for tasks put away", () => {
        expect(deleteLabel("removed", 0, false)).toBe("Delete");
        expect(deleteLabel("branches", 3, false)).toBe("Delete 3");
        expect(deleteLabel("branches", 3, true)).toBe("Deleting…");
        expect(deleteLabel("put_away", 72, false)).toBe("Remove 72");
        expect(deleteLabel("put_away", 72, true)).toBe("Removing…");
    });
});

describe("keptNote", () => {
    it("names what was not deleted and why, and says nothing when all went", () => {
        expect(keptNote({ deleted: ["a"], kept: [], notes: [] })).toBeNull();
        const kept = [{ key: "shop:x", name: "x", reason: "git would not delete it" }];
        expect(keptNote({ deleted: [], kept, notes: [] })).toBe(
            "Not deleted: x (git would not delete it).",
        );
    });

    it("says what did not go as set up, after what was not deleted", () => {
        const kept = [{ key: "shop:x", name: "x", reason: "it runs elsewhere" }];
        const notes = ["shop / y: the branch ada/y was kept: 1 commit(s) on it are on neither"];
        expect(keptNote({ deleted: ["shop:y"], kept: [], notes })).toBe(
            `Not everything went as set up: ${notes[0]}.`,
        );
        expect(keptNote({ deleted: ["shop:y"], kept, notes })).toBe(
            `Not deleted: x (it runs elsewhere). Not everything went as set up: ${notes[0]}.`,
        );
    });
});

describe("removedTasks", () => {
    const one = item("shop:one", { task: "one" });
    const two = item("shop:two", { task: "two" });

    it("names the tasks put away that a clean-up removed, and nothing for other kinds", () => {
        const cleaned = { deleted: ["shop:two"], kept: [], notes: [] };
        expect(removedTasks("put_away", [one, two], cleaned)).toEqual([
            { project: "shop", task: "two" },
        ]);
        expect(removedTasks("removed", [one, two], cleaned)).toEqual([]);
    });
});

describe("items", () => {
    it("names a removed worktree by its task, and a snapshot by its repository", () => {
        const removed = item("/w/shop/.removed/a-1-2", { task: "fix-login" });
        expect(itemTitle("removed", removed)).toBe("shop / fix-login");
        expect(itemTitle("removed", item("/w/shop/.removed/odd"))).toBe(
            "shop / /w/shop/.removed/odd",
        );
        expect(itemTitle("snapshots", item("shop:", { name: "staging" }))).toBe("shop / staging");
        expect(itemTitle("branches", item("shop:ada/x", { name: "ada/x" }))).toBe("ada/x");
        const store = "/data/checkpoints/9";
        expect(itemTitle("checkpoints", item(store, { task: "fix-login" }))).toBe(
            "shop / fix-login",
        );
        expect(itemTitle("checkpoints", item(store, { project: "" }))).toBe(store);
        const done = item("shop:dark-mode", { name: "/w/shop/dark-mode", task: "dark-mode" });
        expect(itemTitle("put_away", done)).toBe("shop / dark-mode");
    });

    it("names a removed task's devices by their task where it is known, else by their folder", () => {
        const folder = "/data/devices/9";
        const devices = item(folder, { task: "checkout", reason: "its task is gone" });
        expect(itemTitle("devices", devices)).toBe("shop / checkout");
        expect(itemTitle("devices", item(folder, { project: "" }))).toBe(folder);
        const since = { ...devices, since: NOW - 2 * DAY };
        expect(itemDetail("devices", since, NOW)).toBe("its task is gone · changed 2 days ago");
    });

    it("says whose it was, why it is there and since when, and its size apart", () => {
        const branch = item("shop:ada/x", {
            task: "x",
            reason: "1 commit on it is on neither main nor a remote",
            since: NOW - 3 * DAY,
        });
        expect(itemDetail("branches", branch, NOW)).toBe(
            "of x · 1 commit on it is on neither main nor a remote · removed 3 days ago",
        );
        const snapshot = item("shop:", {
            task: "one",
            reason: "new tasks start from it",
            since: NOW - 20 * DAY,
            bytes: 640_000_000,
        });
        expect(itemDetail("snapshots", snapshot, NOW)).toBe(
            "from one · new tasks start from it · taken 2 weeks ago",
        );
        expect(itemSize(snapshot)).toBe("640 MB");
        expect(itemSize(branch)).toBeNull();
        const done = item("shop:dark-mode", {
            task: "dark-mode",
            reason: "you put it away",
            since: NOW - 5 * DAY,
            bytes: 23_700_000_000,
        });
        expect(itemDetail("put_away", done, NOW)).toBe("you put it away · done 5 days ago");
        const unmeasured = item("shop:big", { task: "big", reason: "you put it away" });
        expect(itemSize({ ...unmeasured, unmeasured: true })).toBe("not measured");
    });
});

const run = (extra: Partial<CleanupRun> = {}): CleanupRun => ({
    kind: "put_away",
    began: 1000,
    total: 3,
    finished: 0,
    current: null,
    cleaned: { deleted: [], kept: [], notes: [] },
    ended: false,
    failed: null,
    ...extra,
});

describe("kindButton", () => {
    it("asks to clean up, waiting while there is nothing", () => {
        expect(kindButton("removed", 2, null)).toEqual({
            text: "Clean up…",
            verb: "Clean up",
            disabled: false,
            running: false,
        });
        expect(kindButton("removed", 0, null).disabled).toBe(true);
    });

    it("says its own clean-up is under way, and still opens its dialog", () => {
        expect(kindButton("put_away", 1, run())).toEqual({
            text: "Removing…",
            verb: "Removing",
            disabled: false,
            running: true,
        });
        expect(kindButton("removed", 1, run({ kind: "removed" })).text).toBe("Deleting…");
        // Another kind's clean-up, or one that ended, leaves it as it is.
        expect(kindButton("removed", 1, run()).text).toBe("Clean up…");
        expect(kindButton("put_away", 1, run({ ended: true })).text).toBe("Clean up…");
    });

    it("finds the clean-up a kind's row tells of", () => {
        expect(runOfKind(run(), "put_away")).toEqual(run());
        expect(runOfKind(run(), "removed")).toBeNull();
        expect(runOfKind(null, "removed")).toBeNull();
    });
});

describe("laterRun", () => {
    it("keeps the later run, and of one run the one further on", () => {
        const first = run({ began: 1000, ended: true });
        const second = run({ began: 2000 });
        expect(laterRun(null, null)).toBeNull();
        expect(laterRun(null, second)).toBe(second);
        expect(laterRun(second, null)).toBe(second);
        expect(laterRun(first, second)).toBe(second);
        // An answer about the first, arriving after the second was heard, is not taken.
        expect(laterRun(second, first)).toBe(second);
        const on = run({ finished: 1, current: "shop:b" });
        const before = run({ finished: 1 });
        expect(laterRun(on, before)).toBe(on);
        expect(laterRun(before, on)).toBe(on);
        const ended = run({ finished: 1, ended: true, failed: "what ran it was cut short" });
        expect(laterRun(ended, on)).toBe(ended);
        const listed = run({ total: 3 });
        expect(laterRun(listed, run({ total: 0 }))).toBe(listed);
        // Neither further on: the one heard last.
        const again = run();
        expect(laterRun(run(), again)).toBe(again);
    });
});

describe("refusedRun", () => {
    it("shows the core's own run where it says more, else one that did not go ahead", () => {
        const underWay = run({ began: 500 });
        expect(refusedRun("branches", 1000, "refused", underWay)).toBe(underWay);
        const since = run({ began: 1200, ended: true, failed: "it could not list them again" });
        expect(refusedRun("put_away", 1000, "refused", since)).toBe(since);
        const old = run({ began: 500, ended: true });
        expect(refusedRun("branches", 1000, "no answer", old)).toEqual(
            run({ kind: "branches", total: 0, ended: true, failed: "no answer" }),
        );
        expect(refusedRun("branches", 1000, "no answer", null).failed).toBe("no answer");
    });
});

describe("runSaid", () => {
    const words = wordsFor("plain");
    const listed = [item("shop:dark-mode", { task: "dark-mode" }), item("shop:b", { task: "b" })];

    it("says how far a clean-up under way is, and what it removes now", () => {
        expect(runSaid(run({ total: 0 }), listed, words)).toEqual({
            line: "Removing put-away tasks: listing them again…",
            detail: null,
            share: null,
            problem: false,
        });
        const going = run({ finished: 1, current: "shop:dark-mode", total: 4 });
        expect(runSaid(going, listed, words)).toEqual({
            line: "Removing put-away tasks: 1 of 4 done",
            detail: "Now shop / dark-mode",
            share: 0.25,
            problem: false,
        });
        // One no longer listed is named by its key.
        const unlisted = run({ kind: "branches", current: "shop:gone", total: 2 });
        expect(runSaid(unlisted, [], words).detail).toBe("Now shop:gone");
    });

    it("says how one ended: all of it, some with why not, or not at all", () => {
        const deleted = ["shop:a", "shop:b", "shop:c"];
        const all = run({ finished: 3, ended: true, cleaned: { deleted, kept: [], notes: [] } });
        expect(runSaid(all, listed, words)).toMatchObject({
            line: "Last clean-up of put-away tasks: 3 removed.",
            detail: null,
            problem: false,
        });
        const kept = [{ key: "shop:c", name: "/w/shop/c", reason: "it could not be deleted" }];
        const some = run({
            finished: 3,
            ended: true,
            cleaned: { deleted: ["shop:a", "shop:b"], kept, notes: [] },
        });
        expect(runSaid(some, listed, words)).toMatchObject({
            line: "Last clean-up of put-away tasks: 2 of 3 removed.",
            detail: "Not deleted: /w/shop/c (it could not be deleted).",
            problem: true,
        });
        const cut = run({
            finished: 1,
            ended: true,
            failed: "what ran it was cut short",
            cleaned: { deleted: ["shop:a"], kept: [], notes: [] },
        });
        expect(runSaid(cut, listed, words)).toMatchObject({
            line: "Last clean-up of put-away tasks: 1 of 3 removed.",
            detail: "It stopped before it was done: what ran it was cut short.",
            problem: true,
        });
        const refused = run({
            kind: "stale",
            total: 0,
            ended: true,
            failed: "a clean-up is under way",
        });
        expect(runSaid(refused, [], words)).toMatchObject({
            line: "The clean-up of stale worktrees did not go ahead.",
            detail: "A clean-up is under way.",
            problem: true,
        });
    });
});

describe("runProblem", () => {
    const kept = [{ key: "shop:c", name: "c", reason: "git would not delete it" }];

    it("is nothing for a clean-up that did everything asked", () => {
        const all = run({
            finished: 3,
            ended: true,
            cleaned: { deleted: ["a"], kept: [], notes: [] },
        });
        expect(runProblem(all)).toBeNull();
    });

    it("says what was kept, and why it stopped short or did not go ahead", () => {
        const some = run({ ended: true, cleaned: { deleted: [], kept, notes: [] } });
        expect(runProblem(some)).toBe("Not deleted: c (git would not delete it).");
        const cut = run({
            finished: 1,
            ended: true,
            failed: "what ran it was cut short",
            cleaned: { deleted: [], kept, notes: [] },
        });
        expect(runProblem(cut)).toBe(
            "It stopped before it was done: what ran it was cut short. Not deleted: c (git would not delete it).",
        );
        const refused = run({ total: 0, ended: true, failed: "a clean-up is under way" });
        expect(runProblem(refused)).toBe("A clean-up is under way.");
    });
});

describe("follows", () => {
    const shown = 5000;

    it("follows a run of any kind begun since, seen running, or running now", () => {
        expect(follows(run({ began: 6000, ended: true }), shown, null)).toBe(true);
        expect(follows(run({ kind: "stale", began: 6000 }), shown, null)).toBe(true);
        expect(follows(run({ began: 4000, ended: true }), shown, 4000)).toBe(true);
        // Found running as it was shown, before it was seen so.
        expect(follows(run({ began: 4000 }), shown, null)).toBe(true);
    });

    it("does not follow one that had ended before it was shown", () => {
        expect(follows(run({ began: 4000, ended: true }), shown, null)).toBe(false);
        expect(follows(run({ began: 4000, ended: true }), shown, 3000)).toBe(false);
    });
});

describe("followedRun", () => {
    const opened = 5000;

    it("follows a run of its kind begun since it opened, or one it saw running", () => {
        const since = run({ began: 6000 });
        expect(followedRun(since, "put_away", opened, null)).toBe(since);
        const seenRunning = run({ began: 4000, ended: true });
        expect(followedRun(seenRunning, "put_away", opened, 4000)).toBe(seenRunning);
        const running = run({ began: 4000 });
        expect(followedRun(running, "put_away", opened, null)).toBe(running);
    });

    it("follows nothing else: an older run, another kind, or none", () => {
        expect(followedRun(run({ began: 4000, ended: true }), "put_away", opened, null)).toBeNull();
        expect(followedRun(run({ began: 4000, ended: true }), "put_away", opened, 3000)).toBeNull();
        expect(followedRun(run({ began: 6000 }), "branches", opened, null)).toBeNull();
        expect(followedRun(null, "put_away", opened, 4000)).toBeNull();
    });
});

describe("cleanupLeft", () => {
    const none: Cleanup = {
        put_away: [],
        removed: [],
        branches: [],
        stale: [],
        snapshots: [],
        checkpoints: [],
        browsers: [],
        devices: [],
        schedule_images: [],
    };
    const listed: Cleanup = {
        ...none,
        branches: [item("shop:a"), item("shop:b"), item("shop:c")],
        stale: [item("shop:a")],
    };

    it("leaves out what the run deleted of its kind, as it deletes each", () => {
        const kept = [{ key: "shop:c", name: "c", reason: "git would not delete it" }];
        const going = run({
            kind: "branches",
            current: "shop:b",
            cleaned: { deleted: ["shop:a"], kept, notes: [] },
        });
        const left = cleanupLeft(listed, going);
        // What it deletes now and what it kept stay; another kind's same key too.
        expect(left.branches.map((one) => one.key)).toEqual(["shop:b", "shop:c"]);
        expect(left.stale).toBe(listed.stale);
        expect(listed.branches).toHaveLength(3);
    });

    it("leaves the listing as it is without a run, or before the run deleted anything", () => {
        expect(cleanupLeft(listed, null)).toBe(listed);
        expect(cleanupLeft(listed, run({ kind: "branches" }))).toBe(listed);
    });
});

describe("listingAfter", () => {
    const none: Cleanup = {
        put_away: [],
        removed: [],
        branches: [],
        stale: [],
        snapshots: [],
        checkpoints: [],
        browsers: [],
        devices: [],
        schedule_images: [],
    };
    const listed: Cleanup = {
        ...none,
        put_away: [item("shop:x"), item("shop:y")],
        branches: [item("shop:a"), item("shop:b"), item("shop:c")],
    };
    const nothing = { deleted: [], kept: [], notes: [] };

    it("keeps what a run of the same kind deleted out, while the next one runs", () => {
        const kept = [{ key: "shop:c", name: "c", reason: "git would not delete it" }];
        const first = run({
            kind: "branches",
            began: 1000,
            ended: true,
            cleaned: { deleted: ["shop:a"], kept, notes: [] },
        });
        const held = listingAfter(listed, first);
        // The kept one is ticked and asked for again; listing again has not answered yet.
        const second = run({ kind: "branches", began: 2000, current: "shop:c", cleaned: nothing });
        const shown = held && cleanupLeft(held, second);
        expect(shown?.branches.map((one) => one.key)).toEqual(["shop:b", "shop:c"]);
        const ended = { ...second, current: null, ended: true };
        const after = held && cleanupLeft(held, ended);
        expect(after?.branches.map((one) => one.key)).toEqual(["shop:b", "shop:c"]);
    });

    it("keeps what a run of another kind deleted out, while the next one runs", () => {
        const first = run({
            began: 1000,
            ended: true,
            cleaned: { deleted: ["shop:x", "shop:y"], kept: [], notes: ["shop / x: a note"] },
        });
        const held = listingAfter(listed, first);
        const second = run({
            kind: "branches",
            began: 2000,
            cleaned: { deleted: ["shop:b"], kept: [], notes: [] },
        });
        const shown = held && cleanupLeft(held, second);
        expect(shown?.put_away).toEqual([]);
        expect(shown?.branches.map((one) => one.key)).toEqual(["shop:a", "shop:c"]);
    });

    it("holds nothing while nothing was listed yet", () => {
        expect(listingAfter(null, run({ ended: true }))).toBeNull();
    });
});

describe("noneLeftSaid", () => {
    it("says none is left in its kind's verb", () => {
        expect(noneLeftSaid("put_away")).toBe("None left to remove.");
        expect(noneLeftSaid("branches")).toBe("None left to delete.");
        expect(noneLeftSaid("snapshots")).toBe("None left to delete.");
    });
});

describe("itemProgress", () => {
    it("says where an item is in its kind's clean-up", () => {
        const kept = [{ key: "shop:c", name: "c", reason: "git would not delete it" }];
        const going = run({
            kind: "branches",
            current: "shop:b",
            cleaned: { deleted: ["shop:a"], kept, notes: [] },
        });
        expect(itemProgress(going, "branches", "shop:b")).toBe("Deleting…");
        expect(itemProgress(going, "branches", "shop:c")).toBe(
            "Not deleted: git would not delete it",
        );
        expect(itemProgress(going, "branches", "shop:d")).toBeNull();
        expect(itemProgress(going, "stale", "shop:b")).toBeNull();
        expect(itemProgress(null, "branches", "shop:b")).toBeNull();
        expect(itemProgress(run({ current: "shop:a" }), "put_away", "shop:a")).toBe("Removing…");
    });
});

describe("age", () => {
    it("says how long ago, in the largest unit that fits", () => {
        expect(age(NOW - 60, NOW)).toBe("today");
        expect(age(NOW + 60, NOW)).toBe("today");
        expect(age(NOW - DAY, NOW)).toBe("yesterday");
        expect(age(NOW - 13 * DAY, NOW)).toBe("13 days ago");
        expect(age(NOW - 14 * DAY, NOW)).toBe("2 weeks ago");
        expect(age(NOW - 90 * DAY, NOW)).toBe("3 months ago");
        expect(age(NOW - 800 * DAY, NOW)).toBe("2 years ago");
    });
});

describe("shortAge", () => {
    it("says how long it has been in a few letters, in the largest unit that fits", () => {
        expect(shortAge(NOW - 59, NOW)).toBe("now");
        expect(shortAge(NOW + 60, NOW)).toBe("now");
        expect(shortAge(NOW - 20 * 60, NOW)).toBe("20 min");
        expect(shortAge(NOW - 2 * 3600 - 59 * 60, NOW)).toBe("2h");
        expect(shortAge(NOW - DAY, NOW)).toBe("1 day");
        expect(shortAge(NOW - 3 * DAY, NOW)).toBe("3 days");
        expect(shortAge(NOW - 14 * DAY, NOW)).toBe("2 weeks");
    });
});

describe("kindWording", () => {
    it("speaks in the style's words", () => {
        expect(kindWording("branches", wordsFor("plain")).label).toBe("Branches of removed tasks");
        expect(kindWording("removed", wordsFor("colony")).label).toBe("Removed cells");
        expect(kindWording("snapshots", wordsFor("colony")).title).toBe("Forget cocoons?");
        expect(kindWording("checkpoints", wordsFor("plain")).label).toBe(
            "Checkpoints of removed tasks",
        );
        expect(kindWording("put_away", wordsFor("plain")).label).toBe("Put-away tasks");
        expect(kindWording("put_away", wordsFor("colony")).title).toBe("Remove put-away broods?");
        expect(kindWording("devices", wordsFor("plain")).title).toBe(
            "Delete the devices of removed tasks?",
        );
        const images = kindWording("schedule_images", wordsFor("plain"));
        expect(images.label).toBe("Pasted images of schedules that are gone");
        expect(images.detail).toBe("kept for new tasks never started");
    });

    it("lists every kind, the schedules' pasted images last", () => {
        expect(CLEANUP_KINDS.at(-1)).toBe("schedule_images");
        expect(new Set(CLEANUP_KINDS).size).toBe(CLEANUP_KINDS.length);
    });
});
