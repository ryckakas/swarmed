import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AnswerGone, AnswerLost, type Api, NotSent, type RemoteLink } from "./client";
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

    /** The sample once `word` was sent in it and its turn is over. */
    async function primed(word: string) {
        const now = sample("?remote");
        await now.api.sessionSend(IDLE, word);
        await vi.advanceTimersByTimeAsync(5000);
        expect(now.stands()).toEqual({ up: true });
        return now;
    }

    /** What `call` came to, once it did. */
    const cameOf = (call: Promise<unknown>) =>
        call.then(
            (answer) => ({ answer }),
            (error: unknown) => ({ error }),
        );

    it.each([
        ["lose answer", 1, { answer: null }],
        ["lose answer gone", 1, { error: expect.any(AnswerGone) }],
        ["lose refusal gone", 0, { error: expect.any(AnswerGone) }],
        ["lose press", 0, { error: expect.any(NotSent) }],
    ])(
        "says after %s what came of the next thing pressed, once the link is back",
        async (word, done, came) => {
            const { api, link, stands } = await primed(word);
            const [sought, settled] = [vi.fn(), vi.fn()];
            const call = api.sessionSend(IDLE, "Said once");
            link.whenSought(call, sought);
            const over = cameOf(call);
            void over.then(settled);
            await vi.advanceTimersByTimeAsync(0);
            expect(stands()).toMatchObject({ up: false, kind: "silent" });
            expect(sought).toHaveBeenCalledOnce();
            await vi.advanceTimersByTimeAsync(10_000);
            expect(settled).not.toHaveBeenCalled();
            await vi.advanceTimersByTimeAsync(2000);
            expect(await over).toEqual(came);
            expect(await said(api)).toHaveLength(done);
        },
    );

    it("names what is pressed, and has nothing of a page before this one", async () => {
        const { api, link } = sample("?remote");
        const named = vi.fn();
        link.whenNamed(api.sessionSend(IDLE, "Hello"), named);
        link.whenNamed(api.overview(), named);
        await vi.advanceTimersByTimeAsync(0);
        expect(named).toHaveBeenCalledOnce();
        const [press] = named.mock.calls[0] ?? [];
        expect(press).toEqual({
            command: "session_send",
            key: expect.any(String),
            run: expect.any(String),
        });
        await expect(link.askAfter(press)).rejects.toThrow(NotSent);
    });

    it.each([
        ["lose answer unsaid", 1],
        ["lose press unsaid", 0],
    ])("cannot say it after %s, as an older Mac", async (word, done) => {
        const { api, link, stands } = await primed(word);
        const sought = vi.fn();
        const call = api.sessionSend(IDLE, "Said once");
        link.whenSought(call, sought);
        const { error } = (await cameOf(call)) as { error: AnswerLost };
        expect(error).toBeInstanceOf(AnswerLost);
        expect(error.ask).toBeUndefined();
        expect(sought).not.toHaveBeenCalled();
        expect(stands()).toMatchObject({ up: false, kind: "silent" });
        await vi.advanceTimersByTimeAsync(12_000);
        expect(await said(api)).toHaveLength(done);
    });

    it("has what the Mac refused found out as that, and what is needed missed", async () => {
        const refused = await primed("lose answer");
        const gone = await primed("lose answer gone");
        const calls = [
            cameOf(refused.api.sessionRename(-1, "Nobody")),
            cameOf(gone.api.sessionNew("storefront", "dark-mode", {} as never)),
        ];
        await vi.advanceTimersByTimeAsync(12_000);
        const [first, second] = await Promise.all(calls);
        expect(first).toEqual({ error: expect.any(String) });
        expect(second).toEqual({ error: expect.any(AnswerGone) });
    });

    const said = async (api: Api) => {
        const { events } = await api.sessionEvents(IDLE);
        return events.filter((one) => one.type === "user_message" && one.text === "Said once");
    };

    it("loses the start of a task, not the naming that comes before it", async () => {
        const { api, stands } = sample("?remote");
        await api.sessionSend(IDLE, "lose answer");
        await vi.advanceTimersByTimeAsync(5000);
        const named = api.taskNameFor("storefront", "Show the tax", null, "default");
        await vi.advanceTimersByTimeAsync(5000);
        await expect(named).resolves.not.toThrow();
        expect(stands()).toEqual({ up: true });
        void cameOf(api.sessionSend(IDLE, "Said once"));
        expect(stands()).toMatchObject({ up: false });
    });
});
