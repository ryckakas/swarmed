import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AnswerLost, NotSent, type RemoteLink } from "./client";
import { createMockApi } from "./mock";

/** A session of the sample that is idle. */
const IDLE = 6;

function sample(search: string) {
    const api = createMockApi(search);
    const link = api.remote as RemoteLink;
    return { api, link, stands: () => link.standing() };
}

describe("the sample's link to its Mac", () => {
    beforeEach(() => {
        vi.useFakeTimers();
    });
    afterEach(() => {
        vi.useRealTimers();
    });

    it("is up, until the address has it go a little after the page was opened, for good", () => {
        const { stands } = sample("?remote");
        for (const kind of ["offline", "silent"]) {
            const { link, stands: gone } = sample(`?remote&link=${kind}`);
            expect(gone()).toEqual({ up: true });
            vi.advanceTimersByTime(3000);
            expect(gone()).toMatchObject({ up: false, kind, trying: false });
            link.retry();
            expect(gone()).toMatchObject({ kind, trying: true });
            vi.advanceTimersByTime(60_000);
            expect(gone()).toMatchObject({ up: false, kind, trying: false });
        }
        expect(stands()).toEqual({ up: true });
    });

    it("is lost for a while by a word, in which nothing is sent, and then has all read again", async () => {
        const { api, stands } = sample("?remote");
        const again = vi.fn();
        await api.onEventsLagged(again);
        await api.sessionSend(IDLE, "drop link");
        await vi.advanceTimersByTimeAsync(5000);
        expect(stands()).toMatchObject({ up: false });
        await expect(api.sessionSend(IDLE, "Not now")).rejects.toThrow(NotSent);
        expect(again).not.toHaveBeenCalled();
        await vi.advanceTimersByTimeAsync(12_000);
        expect(stands()).toEqual({ up: true });
        expect(again).toHaveBeenCalledOnce();
    });

    it.each([
        ["lose answer", 1],
        ["lose press", 0],
    ])(
        "loses with %s the answer to the next thing pressed, which was done or not",
        async (word, done) => {
            const { api, stands } = sample("?remote");
            await api.sessionSend(IDLE, word);
            await vi.advanceTimersByTimeAsync(5000);
            expect(stands()).toEqual({ up: true });
            await expect(api.sessionSend(IDLE, "Said once")).rejects.toThrow(AnswerLost);
            expect(stands()).toMatchObject({ up: false, kind: "silent" });
            await vi.advanceTimersByTimeAsync(12_000);
            const { events } = await api.sessionEvents(IDLE);
            const said = events.filter(
                (one) => one.type === "user_message" && one.text === "Said once",
            );
            expect(said).toHaveLength(done);
        },
    );

    it("loses the start of a task, not the naming that comes before it", async () => {
        const { api, stands } = sample("?remote");
        await api.sessionSend(IDLE, "lose answer");
        await vi.advanceTimersByTimeAsync(5000);
        const named = api.taskNameFor("storefront", "Show the tax", null, "default");
        await vi.advanceTimersByTimeAsync(5000);
        await expect(named).resolves.not.toThrow();
        expect(stands()).toEqual({ up: true });
        await expect(api.sessionSend(IDLE, "Said once")).rejects.toThrow(AnswerLost);
    });
});
