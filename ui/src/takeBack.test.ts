import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LINK_UP } from "./api/client";
import type { Project, QueuedMessage } from "./api/types";
import { withAppContexts } from "./mcpApps";
import { joined, NO_DRAFT } from "./sending";
import { useStore } from "./store";
import { NO_LONGER_WAITS, RENEW_MS, STILL_WAITS, takeBack, useLeaving } from "./takeBack";
import { losing } from "./testLost";
import { withFiles } from "./transcript";

const draft = (text: string, files: string[] = []) => ({ ...NO_DRAFT, text, files });

describe("what the message box holds once a message comes back", () => {
    it("is the message, before what was written since", () => {
        expect(joined(draft("first"), NO_DRAFT)).toEqual(draft("first"));
        expect(joined(draft("first"), draft("second")).text).toBe("first\n\nsecond");
        expect(joined(NO_DRAFT, draft("second")).text).toBe("second");
    });

    it("has the files and images of both, a file of both once", () => {
        const image = { key: 1, data: "aa", mediaType: "image/png" } as never;
        const now = { ...draft("", ["/b.md", "/a.md"]), images: [image] };
        const both = joined(draft("", ["/a.md"]), now);
        expect(both.files).toEqual(["/a.md", "/b.md"]);
        expect(both.images).toEqual([image]);
    });
});

describe("taking a waiting message back", () => {
    const api = { sessionQueue: vi.fn(), sessionQueueHold: vi.fn(), sessionQueueEdit: vi.fn() };
    const waiting = { id: 7, text: withFiles("Fix the test.", ["/a.md"]) };

    beforeEach(() => {
        api.sessionQueue.mockResolvedValue([waiting]);
        api.sessionQueueHold.mockResolvedValue(true);
        api.sessionQueueEdit.mockResolvedValue([]);
        useStore.setState({ drafts: {}, appContexts: {}, queues: { 3: [waiting] } });
    });
    afterEach(() => vi.resetAllMocks());

    it("holds it, puts it in the box, and takes it out of the queue", async () => {
        useStore.getState().editDraft(3, { text: "And this." });
        await takeBack(api, 3, waiting);
        expect(api.sessionQueueHold).toHaveBeenCalledExactlyOnceWith(3, 7);
        expect(api.sessionQueueEdit).toHaveBeenCalledExactlyOnceWith(3, 7, "", []);
        expect(useStore.getState().drafts[3]).toMatchObject({
            text: "Fix the test.\n\nAnd this.",
            files: ["/a.md"],
        });
        expect(useStore.getState().queues[3]).toEqual([]);
    });

    it("brings nothing back of one that went to the agent meanwhile", async () => {
        api.sessionQueueHold.mockResolvedValue(false);
        await takeBack(api, 3, waiting);
        expect(api.sessionQueueEdit).not.toHaveBeenCalled();
        expect(useStore.getState().drafts[3]).toBeUndefined();
    });

    it("leaves a message alone that only has the number of the one shown", async () => {
        api.sessionQueue.mockResolvedValue([{ id: 7, text: "Another, since the Mac restarted." }]);
        await takeBack(api, 3, waiting);
        expect(api.sessionQueueEdit).not.toHaveBeenCalled();
        expect(useStore.getState().drafts[3]).toBeUndefined();
    });

    it("keeps what an app left for the agent with it, apart from its words", async () => {
        const text = withAppContexts("Look.", [{ server: "maps", text: "Berlin" }]);
        api.sessionQueue.mockResolvedValue([{ id: 8, text }]);
        await takeBack(api, 3, { id: 8, text });
        expect(useStore.getState().drafts[3]?.text).toBe("Look.");
        expect(useStore.getState().appContexts[3]).toMatchObject([
            { server: "maps", text: "Berlin" },
        ]);
    });
});

/**
 * Session 3's queue as the core keeps it (`queue.rs`): one hold, which lapses, and a send that
 * was held back goes as soon as nothing holds the first message.
 */
class MacQueue {
    waiting: QueuedMessage[];
    sent: string[] = [];
    /** Whether the calls that take a message out get through, and whether any does. */
    removes = true;
    reached = true;
    /** Whether the answers to those that got through are lost. */
    answers = true;
    private hold = { id: 0, at: 0 };
    private owed = false;

    constructor(...texts: string[]) {
        this.waiting = texts.map((text, at) => ({ id: at + 1, text }));
        setInterval(() => this.sendOwed(), 500);
    }

    turnEnds() {
        this.owed = true;
        this.sendOwed();
    }

    private sendOwed() {
        const [first, ...rest] = this.waiting;
        const isHeld = first?.id === this.hold.id && Date.now() - this.hold.at < 10_000;
        if (this.owed && first && !isHeld) {
            this.owed = false;
            this.sent.push(first.text);
            this.waiting = rest;
        }
    }

    private through() {
        if (!this.reached) {
            throw new TypeError("Failed to fetch");
        }
    }

    api = {
        sessionQueue: vi.fn(async () => {
            this.through();
            return this.waiting;
        }),
        sessionQueueHold: vi.fn(async (_: number, id: number) => {
            this.through();
            const waits = this.waiting.some((message) => message.id === id);
            this.hold = waits ? { id, at: Date.now() } : this.hold;
            return waits;
        }),
        sessionQueueEdit: vi.fn(async (_: number, id: number) => {
            this.through();
            if (this.removes) {
                this.waiting = this.waiting.filter((message) => message.id !== id);
                this.hold = this.hold.id === id ? { id: 0, at: 0 } : this.hold;
                this.sendOwed();
            }
            if (!(this.removes && this.answers)) {
                throw new TypeError("Failed to fetch");
            }
            return this.waiting;
        }),
    };
}

describe("a message taken back that the queue has still", () => {
    const projects = [{ tasks: [{ sessions: [{ id: 3 }] }] }] as unknown as Project[];
    const box = () => useStore.getState().drafts[3]?.text;
    const said = () => useStore.getState().problem;
    const leaving = () => useLeaving.getState()[3]?.map(({ id }) => id);

    beforeEach(() => {
        vi.useFakeTimers();
        useStore.setState({ drafts: {}, appContexts: {}, queues: {}, projects, problem: null });
    });
    afterEach(() => {
        // Nothing is left for the next test to try.
        expect(leaving()).toEqual([]);
        // The queue's own.
        expect(vi.getTimerCount()).toBe(1);
        vi.useRealTimers();
    });

    /** Presses Take back on the first message of `mac`. */
    async function press(mac: MacQueue) {
        await Promise.all(mac.waiting.slice(0, 1).map((first) => takeBack(mac.api, 3, first)));
    }

    it("is held and tried again until it is out, and never sent", async () => {
        const mac = new MacQueue("Fix the test.", "Then the docs.");
        mac.removes = false;
        await press(mac);
        expect(box()).toBe("Fix the test.");
        expect(leaving()).toEqual([1]);
        expect(said()).toBe(STILL_WAITS);
        mac.turnEnds();
        await vi.advanceTimersByTimeAsync(RENEW_MS * 20);
        expect(mac.sent).toEqual([]);
        expect(mac.api.sessionQueueHold).toHaveBeenCalledTimes(21);
        mac.removes = true;
        await vi.advanceTimersByTimeAsync(RENEW_MS);
        // What was held back for it goes on with the next one.
        expect(mac.sent).toEqual(["Then the docs."]);
        expect(box()).toBe("Fix the test.");
        expect(said()).toBeNull();
    });

    it("goes at the second try where the first failed, and is tried no more", async () => {
        const mac = new MacQueue("Fix the test.");
        mac.api.sessionQueueEdit.mockRejectedValueOnce(new TypeError("Failed to fetch"));
        await press(mac);
        await vi.advanceTimersByTimeAsync(RENEW_MS - 1);
        expect(mac.waiting).toHaveLength(1);
        await vi.advanceTimersByTimeAsync(1);
        expect(mac.waiting).toEqual([]);
        expect(useStore.getState().queues[3]).toEqual([]);
        await vi.advanceTimersByTimeAsync(RENEW_MS * 5);
        expect(mac.api.sessionQueueEdit).toHaveBeenCalledTimes(2);
        expect(said()).toBeNull();
    });

    it("stays in the box and is said once it went from the queue after all", async () => {
        const mac = new MacQueue("Fix the test.");
        mac.removes = false;
        await press(mac);
        mac.reached = false;
        mac.turnEnds();
        await vi.advanceTimersByTimeAsync(20_000);
        expect(mac.sent).toEqual(["Fix the test."]);
        expect(said()).toBe(STILL_WAITS);
        mac.reached = true;
        await vi.advanceTimersByTimeAsync(RENEW_MS);
        expect(said()).toBe(NO_LONGER_WAITS);
        expect(box()).toBe("Fix the test.");
        const tries = mac.api.sessionQueue.mock.calls.length;
        await vi.advanceTimersByTimeAsync(RENEW_MS * 5);
        expect(mac.api.sessionQueue).toHaveBeenCalledTimes(tries);
    });

    it("waits for the link while that is down, and is tried first thing once it is up", async () => {
        const mac = new MacQueue("Fix the test.");
        mac.removes = false;
        const link = (up: boolean) =>
            useStore.setState({
                link: up ? LINK_UP : { up: false, kind: "silent", since: 0, trying: false },
            });
        await press(mac);
        expect(said()).toBe(STILL_WAITS);
        // In the middle of the wait for the next try.
        await vi.advanceTimersByTimeAsync(RENEW_MS / 2);
        mac.reached = false;
        link(false);
        mac.api.sessionQueue.mockClear();
        await vi.advanceTimersByTimeAsync(RENEW_MS * 5);
        expect(mac.api.sessionQueue).not.toHaveBeenCalled();
        expect(said()).toBe(STILL_WAITS);
        mac.reached = true;
        mac.removes = true;
        link(true);
        await vi.advanceTimersByTimeAsync(0);
        expect(mac.waiting).toEqual([]);
        expect(said()).toBeNull();
    });

    it("is said the same way where it was taken out and only the answer was lost", async () => {
        const mac = new MacQueue("Fix the test.");
        mac.answers = false;
        await press(mac);
        expect(said()).toBe(STILL_WAITS);
        await vi.advanceTimersByTimeAsync(RENEW_MS);
        expect(said()).toBe(NO_LONGER_WAITS);
    });

    it("is held anew as soon as an answer is lost, and nothing goes on once that is found", async () => {
        const mac = new MacQueue("One.", "Two.", "Three.");
        const { remote, call } = losing();
        mac.removes = false;
        for (const message of mac.waiting.slice(0, 2)) {
            await takeBack({ ...mac.api, remote }, 3, message);
        }
        const going = call<QueuedMessage[]>();
        mac.api.sessionQueueEdit.mockReset().mockReturnValueOnce(going.answer);
        await vi.advanceTimersByTimeAsync(RENEW_MS);
        // The second of them is asked to go first, and its answer is lost.
        expect(mac.api.sessionQueueEdit.mock.calls.map(([, id]) => id)).toEqual([2]);
        mac.api.sessionQueueHold.mockClear();
        mac.api.sessionQueueEdit.mockImplementation(async (_, id) => {
            mac.waiting = mac.waiting.filter((message) => message.id !== id);
            return mac.waiting;
        });
        going.lose();
        going.give([]);
        await vi.advanceTimersByTimeAsync(0);
        expect(mac.api.sessionQueueEdit).toHaveBeenCalledOnce();
        expect(leaving()).toEqual([1, 2]);
        await vi.advanceTimersByTimeAsync(RENEW_MS);
        expect(mac.api.sessionQueueHold).toHaveBeenCalledExactlyOnceWith(3, 1);
        expect(mac.waiting.map(({ id }) => id)).toEqual([3]);
        expect(leaving()).toEqual([]);
    });

    it.each([
        ["the first", [1, 2]],
        ["the second", [2, 1]],
    ])("is not sent while another is taken back with it, %s pressed first", async (_, order) => {
        const mac = new MacQueue("One.", "Two.", "Three.");
        mac.removes = false;
        const pressed = order.flatMap((id) => mac.waiting.filter((message) => message.id === id));
        await Promise.all(pressed.map((message) => takeBack(mac.api, 3, message)));
        expect(leaving()).toEqual(order);
        mac.turnEnds();
        await vi.advanceTimersByTimeAsync(RENEW_MS * 10);
        expect(mac.sent).toEqual([]);
        mac.removes = true;
        await vi.advanceTimersByTimeAsync(RENEW_MS);
        expect(mac.sent).toEqual(["Three."]);
        expect(box()?.split("\n\n").sort()).toEqual(["One.", "Two."]);
        expect(said()).toBeNull();
    });

    it("comes back once, however often it is pressed", async () => {
        const mac = new MacQueue("Fix the test.");
        mac.removes = false;
        await press(mac);
        await press(mac);
        expect(box()).toBe("Fix the test.");
        mac.removes = true;
        await vi.advanceTimersByTimeAsync(RENEW_MS);
    });

    it("takes nothing else away that the window says went wrong", async () => {
        const mac = new MacQueue("Fix the test.");
        useStore.getState().report("The disk is full.");
        mac.removes = false;
        await press(mac);
        expect(said()).toBe(`The disk is full.\n${STILL_WAITS}`);
        mac.removes = true;
        await vi.advanceTimersByTimeAsync(RENEW_MS);
        expect(said()).toBe("The disk is full.");
    });

    it("is given up with its session, whose queue went with it", async () => {
        const mac = new MacQueue("Fix the test.");
        mac.removes = false;
        await press(mac);
        useStore.setState({ projects: [] });
        await vi.advanceTimersByTimeAsync(RENEW_MS);
        expect(mac.api.sessionQueueEdit).toHaveBeenCalledTimes(1);
        expect(said()).toBeNull();
    });
});
