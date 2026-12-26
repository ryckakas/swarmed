import { createElement } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FileDiff } from "../api/types";
import { drawnAgain, forgotten } from "../testHooks";
import type { DiffRead, Source } from "../useChanges";
import { newest, type ShownDiff, useShownDiff } from "./useShownDiff";

vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));

const taskDiff = vi.hoisted(() => vi.fn());
vi.mock("../api", () => ({ api: { taskDiff } }));

const diff = (text: string, more: Partial<FileDiff> = {}): FileDiff => ({
    text,
    truncated: false,
    ignored: false,
    ...more,
});
const ONE = diff("@@ -1 +1 @@\n+one");
const TWO = diff("@@ -1 +1 @@\n+two");

describe("what becomes of a diff read anew", () => {
    const read = (version: number, of: FileDiff): DiffRead => ({ version, diff: of });
    const shown = read(1, ONE);

    it("is shown at once where nothing is yet, or where it reads the same", () => {
        expect(newest(null, shown)).toBe("take");
        expect(newest(shown, read(2, { ...ONE }))).toBe("take");
    });

    it("is offered where it reads differently, so that no line moves under a finger", () => {
        expect(newest(shown, read(2, TWO))).toBe("offer");
        expect(newest(shown, read(2, { ...ONE, truncated: true }))).toBe("offer");
        // What is said of an ignored file stands above its lines, and would move them.
        expect(newest(shown, read(2, { ...ONE, ignored: true }))).toBe("offer");
    });

    it("is nothing while it is read, once it failed, and where it is what is shown", () => {
        for (const said of [null, "Error: No diff.", shown]) {
            expect(newest(shown, said)).toBe("leave");
        }
        expect(newest(null, "Error: No diff.")).toBe("leave");
    });
});

const SOURCE: Source = { kind: "task", project: "shop", task: "tidy" };
let now: ShownDiff;

function File({ version, picked }: { version: number; picked: boolean }) {
    now = useShownDiff(SOURCE, "a.ts", version, picked);
    return null;
}

describe("the diff shown", () => {
    /** Draws the file until what it asked for is there and shown. */
    async function drawn(version: number, picked = false): Promise<ShownDiff> {
        for (let times = 0; times < 4; times++) {
            drawnAgain(createElement(File, { version, picked }));
            await Promise.resolve().then(() => new Promise((done) => setTimeout(done)));
        }
        return now;
    }

    beforeEach(() => {
        forgotten();
        taskDiff.mockReset().mockResolvedValue(ONE);
    });

    it("stays as it is until the reader takes what was read since", async () => {
        expect((await drawn(1)).shown).toEqual({ version: 1, diff: ONE });
        taskDiff.mockResolvedValue(TWO);
        const { shown, onTake } = await drawn(2);
        expect(shown).toEqual({ version: 1, diff: ONE });
        onTake?.();
        expect(await drawn(2)).toEqual({
            shown: { version: 2, diff: TWO },
            ignored: false,
            onTake: null,
        });
    });

    it("goes along without a word with a version that reads the same", async () => {
        await drawn(1);
        taskDiff.mockResolvedValue({ ...ONE });
        const { shown, onTake } = await drawn(2);
        expect(shown).toMatchObject({ version: 2 });
        expect(onTake).toBeNull();
    });

    it("stays where reading it again failed, and says why where nothing was read before", async () => {
        await drawn(1);
        taskDiff.mockRejectedValue(new Error("No diff."));
        expect(await drawn(2)).toMatchObject({ shown: { version: 1 }, onTake: null });
        forgotten();
        expect(await drawn(1)).toEqual({ shown: "Error: No diff.", ignored: null, onTake: null });
    });

    it("is read once for a file opened with a line picked, and not again while that is", async () => {
        expect((await drawn(1, true)).shown).toEqual({ version: 1, diff: ONE });
        expect(taskDiff).toHaveBeenCalledTimes(1);
        taskDiff.mockResolvedValue(TWO);
        expect((await drawn(2, true)).shown).toEqual({ version: 1, diff: ONE });
        expect(taskDiff).toHaveBeenCalledTimes(1);
        // Once the comment is done, what was missed is read, and offered.
        const { shown, onTake } = await drawn(2);
        expect(taskDiff).toHaveBeenCalledTimes(2);
        expect(shown).toEqual({ version: 1, diff: ONE });
        expect(onTake).not.toBeNull();
    });

    it("is of a file git ignores as soon as anything read of it says so", async () => {
        expect((await drawn(1)).ignored).toBe(false);
        taskDiff.mockResolvedValue({ ...ONE, ignored: true });
        const { onTake, ignored } = await drawn(2);
        expect(ignored).toBe(true);
        expect(onTake).not.toBeNull();
        // Nor is its line sent before the reader takes what says that it no longer is.
        onTake?.();
        taskDiff.mockResolvedValue(ONE);
        expect((await drawn(3)).ignored).toBe(true);
    });
});
