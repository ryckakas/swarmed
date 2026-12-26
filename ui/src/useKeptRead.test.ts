import type { DependencyList, EffectCallback } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LINK_UP, LinkError, type LinkStanding } from "./api/client";
import { READ_AGAIN } from "./linkShown";
import { useStore } from "./store";
import { keptAfterFailure, keptEarly, useKeptRead } from "./useKeptRead";

// The hook without a page: its one state and its one effect, kept from one call to the next as
// React keeps them, so that what it reads and keeps over time can be told.
const held = vi.hoisted(() => ({
    state: null as unknown,
    on: undefined as DependencyList | undefined,
    over: undefined as ReturnType<EffectCallback>,
}));
vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    useState: () => [
        held.state,
        (next: unknown) => {
            held.state = typeof next === "function" ? next(held.state) : next;
        },
    ],
    useEffect: (effect: EffectCallback, on: DependencyList) => {
        if (held.on?.every((one, at) => Object.is(one, on[at]))) {
            return;
        }
        held.over?.();
        held.on = on;
        held.over = effect();
    },
}));

const DOWN: LinkStanding = { up: false, kind: "silent", since: 1, trying: false };
const LIST = { files: ["a.ts"] };
const NEWER = { files: ["a.ts", "b.ts"] };

describe("what is kept of a read", () => {
    it("stays as it was for want of the link, and only of the same thing", () => {
        const kept = { key: "task", said: LIST };
        expect(keptAfterFailure(kept, "task", new LinkError())).toBe(kept);
        const words = "The Mac did not answer.";
        expect(keptAfterFailure(kept, "turn", new LinkError())).toEqual({
            key: "turn",
            said: words,
        });
        expect(keptAfterFailure(null, "task", new LinkError())).toEqual({
            key: "task",
            said: words,
        });
    });

    it("gives way to what the Mac says is wrong", () => {
        const kept = { key: "task", said: LIST };
        expect(keptAfterFailure(kept, "task", "no such task")).toEqual({
            key: "task",
            said: "no such task",
        });
    });

    it("is a first part only until it was read whole", () => {
        expect(keptEarly(null, "task", LIST)).toEqual({ key: "task", said: LIST });
        const whole = { key: "task", said: NEWER };
        expect(keptEarly(whole, "task", LIST)).toBe(whole);
        expect(keptEarly({ key: "task", said: "failed" }, "task", LIST).said).toBe(LIST);
    });
});

describe("useKeptRead", () => {
    const read = vi.fn<() => Promise<object>>();
    /** The hook as it is called for `version`, after which what was asked for comes in. */
    const at = async (version: number, { key = "task", hold = false } = {}) => {
        useKeptRead(key, version, read, hold);
        await vi.advanceTimersByTimeAsync(0);
        return useKeptRead(key, version, read, hold);
    };

    beforeEach(() => {
        vi.useFakeTimers();
        Object.assign(held, { state: null, on: undefined, over: undefined });
        read.mockReset().mockResolvedValue(LIST);
        useStore.setState({ link: LINK_UP });
    });
    afterEach(() => {
        held.over?.();
        useStore.setState({ link: LINK_UP });
        vi.useRealTimers();
    });

    it("keeps what was read when the link is lost, and reads again as soon as it is back", async () => {
        expect(await at(1)).toBe(LIST);
        useStore.setState({ link: DOWN });
        read.mockRejectedValue(new LinkError());
        expect(await at(2)).toBe(LIST);
        await vi.advanceTimersByTimeAsync(60_000);
        expect(read).toHaveBeenCalledTimes(2);
        read.mockResolvedValue(NEWER);
        useStore.setState({ link: LINK_UP });
        expect(await at(2)).toBe(NEWER);
        expect(read).toHaveBeenCalledTimes(3);
    });

    it("tries again after a while where the link itself was never lost", async () => {
        read.mockRejectedValueOnce(new LinkError());
        expect(await at(1)).toBe("The Mac did not answer.");
        await vi.advanceTimersByTimeAsync(READ_AGAIN);
        expect(await at(1)).toBe(LIST);
    });

    it("reads nothing while held, lets nothing in, and reads again as that ends", async () => {
        expect(await at(1)).toBe(LIST);
        let answer: (said: object) => void = () => undefined;
        read.mockReturnValueOnce(new Promise((done) => (answer = done)));
        useKeptRead("task", 2, read);
        // A box opens on a line while the read of the second version is under way.
        expect(await at(2, { hold: true })).toBe(LIST);
        answer(NEWER);
        expect(await at(2, { hold: true })).toBe(LIST);
        expect(await at(3, { hold: true })).toBe(LIST);
        expect(read).toHaveBeenCalledTimes(2);
        read.mockResolvedValue(NEWER);
        expect(await at(3)).toBe(NEWER);
        expect(read).toHaveBeenCalledTimes(3);
    });

    it("shows nothing of one thing in the place of another", async () => {
        expect(await at(1)).toBe(LIST);
        expect(useKeptRead("turn", 1, read)).toBeNull();
        expect(await at(1, { key: "turn" })).toBe(LIST);
    });
});
