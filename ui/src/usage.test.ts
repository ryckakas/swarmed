import { describe, expect, it } from "vitest";
import type { Usage } from "./api/types";
import {
    coverageNote,
    formatBytes,
    formatCost,
    formatCpu,
    formatUsd,
    putAwayDetail,
    totalBytes,
    worktreeBytes,
    worktreeCount,
    worktreeGroups,
} from "./usage";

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
        const usage: Usage = {
            database_bytes: 1000,
            events: 3,
            notes_bytes: 10,
            images_bytes: 2000,
            checkpoints_bytes: 5,
            browsers_bytes: 300,
            repolore_bytes: 7000,
            worktrees: [worktree(500), worktree(null)],
            removed_bytes: 40,
            running: { processes: 1, memory_bytes: 0, cpu_percent: 0 },
            sessions: [],
        };
        expect(totalBytes(usage)).toBe(10_855);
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

    it("lists the first worktrees one by one, sums up the rest, and those put away apart", () => {
        const worktrees = [
            worktree("big", 9000, true),
            worktree("one", 500),
            worktree("two", 300),
            worktree("old", 200, true),
            worktree("three", null),
        ];
        const { listed, rest, putAway } = worktreeGroups(worktrees, 2);
        expect(listed.map((one) => one.task)).toEqual(["one", "two"]);
        expect(rest.map((one) => one.task)).toEqual(["three"]);
        expect(putAway.map((one) => one.task)).toEqual(["big", "old"]);
        expect(worktreeBytes(putAway)).toBe(9200);
        // One not measured counts as nothing.
        expect(worktreeBytes(rest)).toBe(0);
    });

    it("says how many worktrees put away there are, and how many the total leaves out", () => {
        const terms = { worktree: "worktree", worktrees: "worktrees" };
        expect(putAwayDetail([worktree("big", 9000, true)], terms)).toBe(
            "1 worktree, removed under Clean up below",
        );
        const some = [worktree("big", 9000, true), worktree("slow", null, true)];
        expect(putAwayDetail(some, terms)).toBe(
            "2 worktrees (1 not measured, so not counted), removed under Clean up below",
        );
    });

    it("counts every worktree for the line folding them, put away or not", () => {
        const terms = { worktree: "worktree", worktrees: "worktrees" };
        const all = [worktree("one", 500), worktree("slow", null), worktree("big", 9000, true)];
        expect(worktreeCount(all, terms)).toBe("3 worktrees (1 not measured, so not counted)");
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

describe("formatCpu", () => {
    it("keeps a decimal only where it says something", () => {
        expect(formatCpu(0.42)).toBe("0.4%");
        expect(formatCpu(12.6)).toBe("13%");
        expect(formatCpu(180)).toBe("180%");
    });
});
