import { describe, expect, it } from "vitest";
import type { Usage } from "./api/types";
import {
    coverageNote,
    coverageSaid,
    coverageShare,
    diskParts,
    formatBytes,
    formatCost,
    formatCpu,
    formatUsd,
    LISTED_TASKS,
    measuredSaid,
    ownBytes,
    putAwayDetail,
    taskCostsSaid,
    totalBytes,
    warningMarks,
    warningScaleSaid,
    worktreeBytes,
    worktreeCount,
    worktreeGroups,
} from "./usage";

/** A usage measured with every figure given, and the worktrees given. */
function measured(worktrees: Usage["worktrees"], removed = 40): Usage {
    return {
        database_bytes: 1000,
        events: 3,
        notes_bytes: 10,
        images_bytes: 2000,
        checkpoints_bytes: 5,
        browsers_bytes: 300,
        repolore_bytes: 7000,
        worktrees,
        removed_bytes: removed,
        running: { processes: 1, memory_bytes: 0, cpu_percent: 0 },
        sessions: [],
    };
}

describe("formatBytes", () => {
    it("says a size in the unit that fits it", () => {
        expect(formatBytes(0)).toBe("0 B");
        expect(formatBytes(512)).toBe("512 B");
        expect(formatBytes(4_100)).toBe("4.1 kB");
        expect(formatBytes(365_600_000)).toBe("366 MB");
        expect(formatBytes(1_230_000_000)).toBe("1.2 GB");
    });
});

describe("totalBytes", () => {
    it("adds up the database, the notes, the images, the checkpoints, the browsers, repolore, the measured worktrees and what removals left", () => {
        const worktree = (bytes: number | null) => ({
            project: "p",
            task: "t",
            path: "/w",
            bytes,
            put_away: false,
        });
        const usage = measured([worktree(500), worktree(null)]);
        expect(totalBytes(usage)).toBe(10_855);
        expect(ownBytes(usage)).toBe(10_315);
    });
});

describe("diskParts", () => {
    it("shares what is on disk between the worktrees, what removals left and Swarmed's own", () => {
        const one = { project: "p", task: "t", path: "/w", bytes: 9645, put_away: false };
        const parts = diskParts(measured([one], 40));
        expect(parts.worktrees).toBeCloseTo(9645 / 20_000);
        expect(parts.removed).toBeCloseTo(40 / 20_000);
        expect(parts.own).toBeCloseTo(10_315 / 20_000);
    });

    it("shares nothing out of nothing", () => {
        const empty = { ...measured([], 0), database_bytes: 0, notes_bytes: 0, images_bytes: 0 };
        const none = { ...empty, checkpoints_bytes: 0, browsers_bytes: 0, repolore_bytes: 0 };
        expect(diskParts(none)).toEqual({ worktrees: 0, removed: 0, own: 0 });
    });
});

describe("measuredSaid", () => {
    it("says how long ago the figures were measured", () => {
        const at = 1_000_000;
        expect(measuredSaid(at, at + 20_000)).toBe("Measured just now");
        expect(measuredSaid(at, at + 4 * 60_000)).toBe("Measured 4 min ago");
        expect(measuredSaid(at, at + 61 * 60_000)).toBe("Measured an hour ago");
        expect(measuredSaid(at, at + 3 * 3_600_000)).toBe("Measured 3 hours ago");
    });
});

describe("warningMarks", () => {
    it("marks where each level of warnings speaks up on the way to a limit", () => {
        expect(warningMarks("frequent")).toEqual([50, 75, 90]);
        expect(warningMarks("rare")).toEqual([90]);
        expect(warningMarks("none")).toEqual([]);
        expect(warningScaleSaid("frequent", "borrowed biomass")).toBe(
            "Warns at 50, 75 and 90% used, with borrowed biomass, and when requests stop",
        );
        expect(warningScaleSaid("none", "extra usage")).toBe("Warns only when requests stop");
    });
});

describe("worktreeGroups", () => {
    const worktree = (task: string, bytes: number | null, putAway = false) => ({
        project: "p",
        task,
        path: `/w/${task}`,
        bytes,
        put_away: putAway,
    });

    it("lists the largest working worktrees one by one and sums up the rest", () => {
        const worktrees = [
            worktree("big", 9000, true),
            worktree("one", 500),
            worktree("two", 300),
            worktree("three", null),
        ];
        const { listed, rest } = worktreeGroups(worktrees, 2);
        expect(listed.map((one) => one.task)).toEqual(["one", "two"]);
        expect(rest.map((one) => one.task)).toEqual(["three"]);
        // One not measured counts as nothing.
        expect(worktreeBytes(rest)).toBe(0);
    });

    it("sums up every worktree of a task put away apart, however small", () => {
        const worktrees = [
            worktree("one", 900),
            worktree("two", 800),
            worktree("three", 700),
            worktree("old", 5, true),
            worktree("older", null, true),
        ];
        const { listed, putAway } = worktreeGroups(worktrees, 2);
        expect(listed.map((one) => one.task)).toEqual(["one", "two"]);
        expect(putAway.map((one) => one.task)).toEqual(["old", "older"]);
        const terms = { worktree: "worktree", worktrees: "worktrees" };
        expect(putAwayDetail(putAway, terms)).toBe(
            "2 worktrees, 1 not measured, so not counted, removed under Clean up",
        );
    });

    it("counts every worktree for the line folding them, put away or not", () => {
        const terms = { worktree: "worktree", worktrees: "worktrees" };
        const all = [worktree("one", 500), worktree("slow", null), worktree("big", 9000, true)];
        expect(worktreeCount(all, terms)).toBe("3 worktrees, 1 not measured, so not counted");
        expect(worktreeCount([worktree("one", 500)], terms)).toBe("1 worktree");
    });
});

describe("formatUsd", () => {
    it("shows cents for what is small and whole dollars for what is large", () => {
        expect(formatUsd(0)).toBe("$0.00");
        expect(formatUsd(0.004)).toBe("under $0.01");
        expect(formatUsd(3.416)).toBe("$3.42");
        expect(formatUsd(1234.5)).toBe("$1,235");
    });
});

describe("formatCost and coverageNote", () => {
    it("tells a cost no turn reported from a cost of nothing", () => {
        expect(formatCost(0, { turns: 12, priced: 0 })).toBe("not reported");
        expect(formatCost(0, { turns: 12, priced: 12 })).toBe("$0.00");
        // Nothing done at all costs nothing.
        expect(formatCost(0, { turns: 0, priced: 0 })).toBe("$0.00");
        expect(formatCost(1.5, { turns: 12, priced: 4 })).toBe("$1.50");
    });

    it("says how many turns a sum covers only where some reported no cost", () => {
        expect(coverageNote({ turns: 52, priced: 40 }, "turns")).toBe(
            "40 of 52 turns reported a cost",
        );
        expect(coverageNote({ turns: 1240, priced: 1078 }, "molts")).toBe(
            "1,078 of 1,240 molts reported a cost",
        );
        expect(coverageNote({ turns: 52, priced: 52 }, "turns")).toBeNull();
        expect(coverageNote({ turns: 52, priced: 0 }, "turns")).toBeNull();
        expect(coverageNote({ turns: 0, priced: 0 }, "turns")).toBeNull();
    });
});

describe("coverageSaid", () => {
    it("says how many turns a figure covers, whether all, some or none reported a cost", () => {
        expect(coverageSaid({ turns: 14, priced: 11 }, "molts")).toBe(
            "11 of 14 molts reported a cost",
        );
        expect(coverageSaid({ turns: 3, priced: 3 }, "turns")).toBe("3 of 3 turns reported a cost");
        expect(coverageSaid({ turns: 0, priced: 0 }, "turns")).toBe("No turns yet");
        expect(coverageShare({ turns: 4, priced: 3 })).toBe(0.75);
        expect(coverageShare({ turns: 0, priced: 0 })).toBe(0);
    });
});

describe("taskCostsSaid", () => {
    const terms = { task: "brood", tasks: "broods" };
    const task = (usd: number) => ({ project: "p", task: "t", usd });

    it("says how many tasks are listed and what they cost together", () => {
        expect(taskCostsSaid([task(41.3), task(12.75), task(0.4)], terms)).toBe(
            "3 broods · $54.45",
        );
        expect(taskCostsSaid([task(2)], terms)).toBe("1 brood · $2.00");
    });

    it("says they are only the most expensive where the core listed as many as it lists", () => {
        const twelve = Array.from({ length: LISTED_TASKS }, () => task(1));
        expect(taskCostsSaid(twelve, terms)).toBe("The 12 most expensive broods · $12.00");
    });
});

describe("formatCpu", () => {
    it("keeps a decimal only where it says something", () => {
        expect(formatCpu(0.42)).toBe("0.4%");
        expect(formatCpu(12.6)).toBe("13%");
        expect(formatCpu(180)).toBe("180%");
    });
});
