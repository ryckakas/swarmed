import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { type Api, LINK_UP } from "./api/client";
import type { AgentEvent, QueuedMessage } from "./api/types";
import {
    draftWithout,
    knownOf,
    messageFoundOut,
    messageLost,
    messageSought,
    type Sending,
    sendingOf,
    useLostMessages,
} from "./lostMessages";
import { type AppContext, withAppContexts } from "./mcpApps";
import { NO_DRAFT } from "./sending";
import { useStore } from "./store";
import { withFiles } from "./transcript";

const ID = 3;

const draft = (text: string, files: string[] = []) => ({ ...NO_DRAFT, text, files });
const sent = (text: string): AgentEvent => ({ type: "user_message", text });

describe("a box without what came back into it", () => {
    it("has only what was written beside it, before and after", () => {
        const back = draft("Fix it.\n\nSoon.", ["/a.md"]);
        expect(draftWithout(back, back)).toEqual(NO_DRAFT);
        expect(draftWithout(draft("Fix it.\n\nSoon.\n\nThen this."), back)?.text).toBe(
            "Then this.",
        );
        expect(draftWithout(draft("One.\n\nFix it.\n\nSoon.\n\nTwo."), back)?.text).toBe(
            "One.\n\nTwo.",
        );
        const others = draftWithout(draft("Fix it.\n\nSoon.", ["/a.md", "/b.md"]), back);
        expect(others).toEqual(draft("", ["/b.md"]));
    });

    it("still has the photos that are being made for it, which no message went with", () => {
        const making = [{ id: 4 }];
        expect(draftWithout({ ...draft("Fix it."), making }, draft("Fix it."))).toEqual({
            ...NO_DRAFT,
            making,
        });
    });

    it("is not told apart once that was written on", () => {
        expect(draftWithout(draft("Fix it. Now."), draft("Fix it."))).toBeNull();
        expect(draftWithout(draft("Please\nFix it."), draft("Fix it."))).toBeNull();
        expect(draftWithout(draft(""), draft("Fix it."))).toBeNull();
    });
});

describe("a message whose answer was lost", () => {
    /** What the Mac holds, as it answers once it is asked again. */
    let events: AgentEvent[];
    let queue: QueuedMessage[];
    const api = {
        sessionEvents: vi.fn(async () => ({ events, upto: events.length })),
        sessionQueue: vi.fn(async () => queue),
    } as unknown as Api;
    const box = () => useStore.getState().drafts[ID];
    const known = () => knownOf(useLostMessages.getState()[ID]);
    const later = (event: AgentEvent) =>
        useStore.getState().apply({ session_id: ID, event, status: "working" });

    beforeEach(() => {
        vi.useFakeTimers();
        events = [sent("Before.")];
        queue = [];
        useStore.setState({
            ...useStore.getInitialState(),
            panes: [ID],
            selectedSessionId: ID,
            events: { [ID]: events },
            queues: { [ID]: queue },
        });
    });
    afterEach(() => {
        useStore.getState().editDraft(ID, NO_DRAFT);
        expect(known()).toBeNull();
        vi.useRealTimers();
        vi.clearAllMocks();
    });

    /** Sends `text`, whose answer is lost: whether the Mac has it by then, `events` and `queue` say. */
    function lose(text: string, own: Partial<Sending> = {}, contexts: AppContext[] = []) {
        const message = withAppContexts(text, contexts);
        const sending = { ...sendingOf(ID, message, [], true), ...own };
        messageLost(api, ID, { sending, back: draft(text), contexts });
    }
    const looked = () => vi.advanceTimersByTimeAsync(0);

    it("is back in the box, and leaves it where the conversation has it", async () => {
        events = [...events, sent("Fix the test.")];
        lose("Fix the test.");
        expect(box()?.text).toBe("Fix the test.");
        expect(known()).toBe("asked");
        await looked();
        expect(box()).toBeUndefined();
        expect(known()).toBeNull();
    });

    it("leaves it where the queue has it, with its files, and nothing written since", async () => {
        const sending = sendingOf(ID, "Fix the test.", ["/a.md"], true);
        queue = [{ id: 7, text: withFiles("Fix the test.", ["/a.md"]) }];
        useStore.getState().editDraft(ID, { text: "And this." });
        const back = draft("Fix the test.", ["/a.md"]);
        messageLost(api, ID, { sending, back, contexts: [] });
        expect(box()?.text).toBe("Fix the test.\n\nAnd this.");
        await looked();
        expect(box()).toEqual(draft("And this."));
    });

    it("stays where neither has it, and nothing is said of it any more", async () => {
        lose("Fix the test.");
        await looked();
        expect(box()?.text).toBe("Fix the test.");
        expect(known()).toBe("missing");
    });

    it("is not taken for the same words sent before", async () => {
        events = [sent("Go on."), { type: "text", text: "Done." }];
        queue = [{ id: 7, text: "Go on." }];
        useStore.setState({ events: { [ID]: events }, queues: { [ID]: queue } });
        lose("Go on.");
        await looked();
        expect(known()).toBe("missing");
        // The one that waited goes, and is in the conversation instead.
        queue = [];
        useStore.getState().setQueue(ID, queue);
        later(sent("Go on."));
        expect(box()?.text).toBe("Go on.");
        later(sent("Go on."));
        expect(box()).toBeUndefined();
    });

    it("stays, and is said to be unsure, where what was there before is not known", async () => {
        useStore.setState({ events: {} });
        events = [sent("Go on.")];
        lose("Go on.");
        await looked();
        expect(known()).toBe("unsure");
        expect(box()?.text).toBe("Go on.");
    });

    it("stays unsure for a command, which no conversation shows", async () => {
        lose("/model", { shown: false });
        await looked();
        expect(known()).toBe("unsure");
    });

    it("stays as it was written on, and is said to be there", async () => {
        events = [...events, sent("Fix the test.")];
        lose("Fix the test.");
        useStore.getState().editDraft(ID, { text: "Fix the test, please." });
        await looked();
        expect(known()).toBe("there");
        // Nor does it go as it happens to be what was sent, once more.
        useStore.getState().editDraft(ID, { text: "Fix the test." });
        expect(box()?.text).toBe("Fix the test.");
    });

    it("is looked for only once the link is up, and by nothing read before", async () => {
        useStore.setState({ link: { up: false, kind: "silent", since: 0, trying: false } });
        lose("Fix the test.");
        await vi.advanceTimersByTimeAsync(60_000);
        expect(api.sessionQueue).not.toHaveBeenCalled();
        expect(known()).toBe("asked");
        useStore.setState({ link: LINK_UP });
        await looked();
        // The queue alone tells nothing.
        expect(known()).toBe("asked");
        useStore.setState({ events: { [ID]: events } });
        expect(known()).toBe("missing");
    });

    it("takes with it what an app had left for the agent", async () => {
        const context = { toolUseId: "t", server: "maps", text: "Berlin" };
        events = [...events, sent(withAppContexts("Look.", [context]))];
        lose("Look.", {}, [context]);
        expect(useStore.getState().appContexts[ID]).toEqual([context]);
        await looked();
        expect(box()).toBeUndefined();
        expect(useStore.getState().appContexts[ID]).toBeUndefined();
    });

    it("is said to be sought, whatever is read of it, until the Mac said what came of it", async () => {
        const back = draft("Fix the test.");
        const sending = sendingOf(ID, "Fix the test.", [], true);
        messageSought(ID, { sending, back, contexts: [] });
        expect(known()).toBe("sought");
        // Read anew with the link, before the message is run.
        useStore.setState({ events: { [ID]: [...events] }, queues: { [ID]: [...queue] } });
        expect(known()).toBe("sought");
        later(sent("Fix the test."));
        expect(known()).toBe("sought");
        expect(messageFoundOut(api, ID, back, "there")).toBe(true);
        expect(box()).toBeUndefined();
        expect(messageFoundOut(api, ID, back, "there")).toBe(false);
    });

    it("is what the box speaks of first while another came back too", () => {
        expect(knownOf([{ known: "there" }, { known: "sought" }, { known: "asked" }])).toBe(
            "sought",
        );
        expect(knownOf([{ known: "missing" }, { known: "not_done" }])).toBe("not_done");
    });

    it("is one of two, each looked up for itself", async () => {
        events = [...events, sent("Two.")];
        lose("Two.");
        lose("One.");
        expect(box()?.text).toBe("One.\n\nTwo.");
        await looked();
        expect(box()?.text).toBe("One.");
        expect(known()).toBe("missing");
    });
});
