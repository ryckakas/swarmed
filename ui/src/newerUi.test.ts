import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { bridgeTransport } from "./api/bridge";
import type { RemoteLink } from "./api/client";
import { CallsUnderWay, createHttpApi } from "./api/http";
import { keepDrafts } from "./keepDrafts";
import { useKept } from "./keptNotes";
import { followNewerUi, reloadPage } from "./newerUi";
import { typeOwn, unanswered } from "./questions";
import { NO_DRAFT } from "./sending";
import { useStore } from "./store";
import { HELLO, TestApp, testPage } from "./testApp";

const QUESTIONS = [{ question: "Which?", header: "", options: [], multi: false }];
const store = () => useStore.getState();

/** A link whose Mac is updated when the test says so, with calls the test makes. */
function linkUpdated() {
    const calls = new CallsUnderWay();
    // Out of reach, the Mac is waited for until it is back.
    let reached: Promise<void> = Promise.resolve();
    const outOfReach = () => {
        let back: () => void = () => undefined;
        reached = new Promise((done) => (back = done));
        return () => back();
    };
    const listeners = new Set<() => void>();
    const link = {
        onUiChanged: (listener: () => void) => {
            listeners.add(listener);
            return () => listeners.delete(listener);
        },
        settled: () => calls.settled(() => reached),
    } as unknown as RemoteLink;
    const update = () => {
        for (const listener of listeners) {
            listener();
        }
    };
    return { link, calls, update, outOfReach };
}

/** Longer than the page waits once the calls are answered. */
const settle = () => vi.advanceTimersByTimeAsync(1000);

describe("followNewerUi", () => {
    let stop: () => void = () => undefined;
    const load = vi.fn();
    const following = () => {
        const mac = linkUpdated();
        stop = followNewerUi(mac.link, load);
        return mac;
    };

    beforeEach(() => {
        vi.useFakeTimers();
        load.mockClear();
        useStore.setState({
            uiNewer: false,
            choosingPhotos: false,
            drafts: {},
            recalls: {},
            halfAnswers: {},
            reviews: {},
            panes: [],
            selectedSessionId: null,
            windowOf: null,
        });
    });
    afterEach(() => {
        stop();
        useStore.setState({ uiNewer: false, drafts: {}, halfAnswers: {}, reviews: {} });
        vi.useRealTimers();
    });

    it("loads the page once, with nothing unsent, and not before the Mac was updated", async () => {
        const { update } = following();
        await settle();
        expect(load).not.toHaveBeenCalled();
        update();
        await settle();
        store().editDraft(4, { text: "too late" });
        store().editDraft(4, { text: "" });
        await settle();
        expect(load).toHaveBeenCalledTimes(1);
    });

    const HOLDS: [string, () => void, () => void][] = [
        [
            "a draft",
            () => store().editDraft(4, { text: "half a thought" }),
            () => store().editDraft(4, { text: "" }),
        ],
        [
            "a half-answered question",
            () => store().holdAnswer(4, "q1", typeOwn(QUESTIONS, unanswered(QUESTIONS), "this")),
            () => store().holdAnswer(4, "q1", unanswered(QUESTIONS)),
        ],
        [
            "a line comment, from its first letter",
            () => store().comment(9, { path: "a", line: 1, side: "new", code: "", text: "W" }),
            () => store().comment(9, { path: "a", line: 1, side: "new", code: "", text: "" }),
        ],
    ];

    it.each(HOLDS)("waits for %s, and loads once it is gone", async (_, hold, letGo) => {
        const { update } = following();
        hold();
        update();
        await settle();
        expect(store().uiNewer).toBe(true);
        expect(load).not.toHaveBeenCalled();
        letGo();
        await settle();
        expect(load).toHaveBeenCalledTimes(1);
    });

    it("waits for a send under way, whose message is in no box", async () => {
        const { calls, update } = following();
        let answered: () => void = () => undefined;
        void calls.run(() => new Promise<void>((done) => (answered = done)));
        update();
        await settle();
        expect(load).not.toHaveBeenCalled();
        answered();
        await settle();
        expect(load).toHaveBeenCalledTimes(1);
    });

    it("waits on for a message that came back as it could not be sent", async () => {
        const { calls, update } = following();
        let failed: (error: Error) => void = () => undefined;
        const unsent = { ...NO_DRAFT, text: "send me" };
        calls
            .run(() => new Promise<void>((_, fail) => (failed = fail)))
            .catch(() => store().putDraftBack(4, unsent));
        update();
        await settle();
        failed(new Error("gone"));
        await settle();
        expect(load).not.toHaveBeenCalled();
        store().editDraft(4, { text: "" });
        await settle();
        expect(load).toHaveBeenCalledTimes(1);
    });

    it("waits for what is typed while the calls are answered", async () => {
        const { calls, update } = following();
        let answered: () => void = () => undefined;
        void calls.run(() => new Promise<void>((done) => (answered = done)));
        update();
        store().editDraft(4, { text: "one more thing" });
        answered();
        await settle();
        expect(load).not.toHaveBeenCalled();
    });

    it("waits for the Mac to be back when the draft goes while it is out of reach", async () => {
        const { update, outOfReach } = following();
        store().editDraft(4, { text: "half a thought" });
        update();
        const back = outOfReach();
        store().editDraft(4, { text: "" });
        await settle();
        expect(load).not.toHaveBeenCalled();
        back();
        await settle();
        expect(load).toHaveBeenCalledTimes(1);
    });

    it("loads nothing as the Mac is back when something was typed meanwhile", async () => {
        const { update, outOfReach } = following();
        update();
        const back = outOfReach();
        await settle();
        store().editDraft(4, { text: "written on the train" });
        back();
        await settle();
        expect(load).not.toHaveBeenCalled();
        store().editDraft(4, { text: "" });
        await settle();
        expect(load).toHaveBeenCalledTimes(1);
    });

    it("holds a draft in the phone app too, which says itself that a newer UI is there", async () => {
        const app = new TestApp({ serve: () => ({ body: { version: "0.9.0", commands: [] } }) });
        const { remote } = createHttpApi(bridgeTransport(app, testPage().page));
        stop = remote ? followNewerUi(remote, load) : stop;
        await settle();
        store().editDraft(4, { text: "half a thought" });
        app.says({ type: "ui", fingerprint: "bb".repeat(32) });
        expect(store().uiNewer).toBe(true);
        await settle();
        expect(load).not.toHaveBeenCalled();
        store().editDraft(4, { text: "" });
        await settle();
        expect(load).toHaveBeenCalledTimes(1);
    });

    it("waits while a photo is chosen, though nothing is unsent so far", async () => {
        const { update } = following();
        useStore.setState({ choosingPhotos: true });
        update();
        await settle();
        expect(load).not.toHaveBeenCalled();
        useStore.setState({ choosingPhotos: false });
        await settle();
        expect(load).toHaveBeenCalledTimes(1);
    });

    describe("where the phone app keeps what is typed", () => {
        let letGo: () => void = () => undefined;
        const keeping = async () => {
            const app = new TestApp({
                hello: { ...HELLO, offers: ["drafts"] },
                serve: () => ({ body: { version: "0.9.0", commands: [] } }),
            });
            const api = createHttpApi(bridgeTransport(app, testPage().page));
            letGo = keepDrafts(
                api,
                Object.assign(new EventTarget(), { visibilityState: "visible" as const }),
            );
            stop = api.remote ? followNewerUi(api.remote, load) : stop;
            await settle();
            return { app, update: () => app.says({ type: "ui", fingerprint: "bb".repeat(32) }) };
        };
        afterEach(() => {
            letGo();
            useStore.setState({ drafts: {}, selectedSessionId: null });
        });

        it("loads with text in another session, once the app has the last of it", async () => {
            const { app, update } = await keeping();
            store().editDraft(4, { text: "half a thought" });
            load.mockImplementationOnce(() =>
                expect(app.toldOf("draft").map(({ text }) => text)).toEqual([
                    JSON.stringify({ text: "half a thought" }),
                ]),
            );
            update();
            await settle();
            expect(load).toHaveBeenCalledTimes(1);
        });

        it("waits for the text on the screen, and loads as that is left", async () => {
            const { update } = await keeping();
            useStore.setState({ selectedSessionId: 4 });
            store().editDraft(4, { text: "half a thought" });
            update();
            await settle();
            expect(load).not.toHaveBeenCalled();
            useStore.setState({ selectedSessionId: null });
            await settle();
            expect(load).toHaveBeenCalledTimes(1);
        });

        it("waits for one that is found too long only as it is handed over", async () => {
            const { update } = await keeping();
            store().editDraft(4, { text: "x".repeat(300_000) });
            update();
            expect(useKept.getState().unkept.size).toBe(1);
            await settle();
            expect(load).not.toHaveBeenCalled();
            store().editDraft(4, { text: "short" });
            await settle();
            expect(load).toHaveBeenCalledTimes(1);
        });
    });

    it("loads nothing once it is stopped, as when pairing is lost", async () => {
        const { update } = following();
        store().editDraft(4, { text: "half" });
        update();
        stop();
        store().editDraft(4, { text: "" });
        await settle();
        expect(load).not.toHaveBeenCalled();
    });
});

describe("reloadPage", () => {
    afterEach(() => vi.unstubAllGlobals());

    it("keeps the sessions on screen by their ids alone, then loads", () => {
        const kept = new Map<string, string>();
        vi.stubGlobal("sessionStorage", {
            setItem: (key: string, value: string) => void kept.set(key, value),
        });
        useStore.setState({ panes: [3, 4], selectedSessionId: 4, windowOf: null });
        const load = vi.fn(() => expect(kept.size).toBe(1));
        reloadPage(load);
        expect(load).toHaveBeenCalledTimes(1);
        expect([...kept.values()].map((value) => JSON.parse(value))).toEqual([
            { panes: [3, 4], focused: 4, tab: null },
        ]);
    });

    it("loads all the same where storage is refused", () => {
        vi.stubGlobal("sessionStorage", {
            setItem: () => {
                throw new Error("refused");
            },
        });
        useStore.setState({ panes: [3], selectedSessionId: 3, windowOf: null });
        const load = vi.fn();
        reloadPage(load);
        expect(load).toHaveBeenCalledTimes(1);
    });
});
