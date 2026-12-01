import { describe, expect, it } from "vitest";
import type { CleanupItem } from "./api/types";
import {
    age,
    deleteLabel,
    initialTicks,
    itemDetail,
    itemTitle,
    keptNote,
    kindSummary,
    kindWording,
    removedTasks,
    shownAtRisk,
    tickedKeys,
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
    ...extra,
});

describe("kindSummary", () => {
    it("counts the items and adds up the sizes of those on disk", () => {
        expect(kindSummary([])).toBe("None");
        expect(kindSummary([item("a"), item("b")])).toBe("2");
        const sized = [item("a", { bytes: 1_200_000 }), item("b"), item("c", { bytes: 300_000 })];
        expect(kindSummary(sized)).toBe("3, 1.5 MB");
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

    it("says whose it was, why it is there, since when and its size", () => {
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
            "from one · new tasks start from it · taken 2 weeks ago · 640 MB",
        );
        const done = item("shop:dark-mode", {
            task: "dark-mode",
            reason: "you put it away",
            since: NOW - 5 * DAY,
            bytes: 23_700_000_000,
        });
        expect(itemDetail("put_away", done, NOW)).toBe(
            "you put it away · done 5 days ago · 23.7 GB",
        );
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

describe("kindWording", () => {
    it("speaks in the style's words", () => {
        expect(kindWording("branches", wordsFor("plain")).label).toBe("Branches of removed tasks");
        expect(kindWording("removed", wordsFor("colony")).label).toBe("Removed cells");
        expect(kindWording("snapshots", wordsFor("colony")).title).toBe("Forget cocoons?");
        expect(kindWording("checkpoints", wordsFor("plain")).label).toBe(
            "Checkpoints of removed tasks",
        );
        expect(kindWording("put_away", wordsFor("plain")).label).toBe("Put away tasks");
        expect(kindWording("put_away", wordsFor("colony")).title).toBe("Remove put away broods?");
    });
});
