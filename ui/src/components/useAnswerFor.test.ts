import { createElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { drawnAgain, forgotten } from "../testHooks";
import { type AnswerFor, PAUSE_MS, useAnswerFor } from "./useAnswerFor";

vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));

/** What was asked, each with the way to answer it when the test says. */
let asked: { words: string; answer(found: string): void; fail(): void }[] = [];
const ask = (words: string) =>
    new Promise<string>((answer, reject) => {
        asked.push({ words, answer, fail: () => reject(new Error("no link")) });
    });

interface Typed {
    words: string;
    on?: boolean;
    tries?: number;
}

let now: AnswerFor<string> | null;
let asking: boolean;

function Box({ words, ...asks }: Typed) {
    ({ answer: now, asking } = useAnswerFor(words, ask, asks));
    return null;
}

/** The box with this typed in it, once `ms` milliseconds have gone by; what it has by then. */
async function typed(typing: Typed, ms = PAUSE_MS) {
    drawnAgain(createElement(Box, typing));
    await vi.advanceTimersByTimeAsync(ms);
    drawnAgain(createElement(Box, typing));
    return now;
}

/** Answers what was asked last, and draws the box again. */
async function answered(typing: Typed, found: string | null) {
    const last = asked.at(-1);
    if (found === null) {
        last?.fail();
    } else {
        last?.answer(found);
    }
    return typed(typing, 0);
}

describe("useAnswerFor", () => {
    beforeEach(() => {
        vi.useFakeTimers();
        forgotten();
        asked = [];
    });
    afterEach(() => vi.useRealTimers());

    it("asks once typing pauses, not at every letter", async () => {
        await typed({ words: "f" }, PAUSE_MS - 1);
        await typed({ words: "fi" }, PAUSE_MS - 1);
        expect(asked).toEqual([]);
        expect(await typed({ words: "fix" })).toBeNull();
        expect(asked.map(({ words }) => words)).toEqual(["fix"]);
        expect(await answered({ words: "fix" }, "one")).toEqual({ words: "fix", found: "one" });
    });

    it("drops an answer to older words that comes after them", async () => {
        await typed({ words: "fix" });
        await typed({ words: "fix login" });
        const [older, newer] = asked;
        newer?.answer("new");
        expect(await typed({ words: "fix login" }, 0)).toEqual({
            words: "fix login",
            found: "new",
        });
        older?.answer("old");
        expect(await typed({ words: "fix login" }, 0)).toEqual({
            words: "fix login",
            found: "new",
        });
    });

    it("keeps the last answer until the next, with the words it is for", async () => {
        await typed({ words: "fix" });
        await answered({ words: "fix" }, "one");
        const older = { words: "fix", found: "one" };
        expect(await typed({ words: "fix login" })).toEqual(older);
        expect(await typed({ words: "" })).toEqual(older);
        expect(asked).toHaveLength(2);
    });

    it("says that asking failed, not that nothing was found", async () => {
        await typed({ words: "fix" });
        expect(await answered({ words: "fix" }, null)).toEqual({ words: "fix", found: null });
    });

    it("says whether an answer is still to come, from the first letter on", async () => {
        await typed({ words: "" });
        expect(asking).toBe(false);
        await typed({ words: "fix" }, 0);
        expect(asking).toBe(true);
        await typed({ words: "fix" });
        expect(asking).toBe(true);
        await answered({ words: "fix" }, null);
        expect(asking).toBe(false);
        await typed({ words: "fix", tries: 1 });
        expect(asking).toBe(true);
        await typed({ words: "fix", tries: 1, on: false });
        expect(asking).toBe(false);
    });

    it("asks nothing while it is off, drops what was asked, and asks anew once it is on", async () => {
        await typed({ words: "fix" });
        await typed({ words: "fix", on: false });
        expect(await answered({ words: "fix", on: false }, "late")).toBeNull();
        await typed({ words: "fix login", on: false });
        expect(asked).toHaveLength(1);
        await typed({ words: "fix login", on: true });
        expect(asked.map(({ words }) => words)).toEqual(["fix", "fix login"]);
    });

    it("asks again for the same words when told to try again", async () => {
        await typed({ words: "fix" });
        await answered({ words: "fix" }, null);
        await typed({ words: "fix", tries: 1 });
        expect(asked).toHaveLength(2);
        expect(await answered({ words: "fix", tries: 1 }, "one")).toEqual({
            words: "fix",
            found: "one",
        });
    });
});
