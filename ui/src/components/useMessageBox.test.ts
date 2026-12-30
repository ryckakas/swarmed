import { createElement, createRef } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { AnswerGone, AnswerLost, NotSent, type RemoteLink } from "../api/client";
import { sampleProjects } from "../api/mock";
import type { AgentEvent, QueuedMessage, Session, SessionStatus, SlashCommand } from "../api/types";
import type { PastedImage } from "../images";
import { isGot, knownOf, useLostMessages } from "../lostMessages";
import { type Draft, NO_DRAFT } from "../sending";
import { useStore } from "../store";
import { findSession } from "../tree";
import { Touch } from "./touch";
import { choiceTyped, type MessageBox, useMessageBox } from "./useMessageBox";

const ID = 3;

const draft = (text: string): Draft => ({ ...NO_DRAFT, text });

/** Draws nothing, and tells what the message box of `session` is. */
function Probe({ session, tell }: { session: Session; tell: (box: MessageBox) => void }) {
    tell(useMessageBox(session, createRef()));
    return null;
}

/**
 * The message box of session 3 holding `text`, as the desktop's has it or, with `touch`, the
 * phone's. A store drawn on the server is its initial state, whatever was set since, so what it
 * holds goes there for this one drawing; what the box then does goes to the store itself.
 */
function boxHolding(
    text: string,
    touch: boolean,
    status: SessionStatus = "idle",
    pictures: Partial<Draft> = {},
): MessageBox {
    const projects = sampleProjects().map((project) => ({
        ...project,
        tasks: project.tasks.map((task) => ({
            ...task,
            sessions: task.sessions.map((one) => (one.id === ID ? { ...one, status } : one)),
        })),
    }));
    const session = findSession(projects, ID);
    if (session === undefined) {
        throw new Error("the sample has no session 3");
    }
    const drafts = { [ID]: { ...draft(text), ...pictures } };
    useStore.setState({ projects, drafts, events: { [ID]: [] } });
    const initial = useStore.getInitialState();
    const before = { projects: initial.projects, drafts: initial.drafts };
    Object.assign(initial, { projects, drafts });
    let box: MessageBox | undefined;
    const probe = createElement(Probe, {
        session,
        tell: (drawn: MessageBox) => {
            box = drawn;
        },
    });
    try {
        renderToStaticMarkup(createElement(Touch, { value: touch }, probe));
    } finally {
        Object.assign(initial, before);
    }
    if (box === undefined) {
        throw new Error("the box was not drawn");
    }
    return box;
}

beforeEach(() => {
    vi.spyOn(api, "sessionSend").mockResolvedValue();
    vi.spyOn(api, "sessionEnqueue").mockResolvedValue([]);
    vi.spyOn(api, "sessionInterrupt").mockResolvedValue();
    vi.spyOn(api, "sessionSideQuestion").mockResolvedValue(undefined as never);
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

const held = () => useStore.getState().drafts[ID]?.text ?? "";

describe.each([
    ["the desktop's", false],
    ["the phone's", true],
])("%s message box", (_whose, touch) => {
    it("sends to an agent that is free, and is empty then", async () => {
        const box = boxHolding("Go on.", touch);
        expect(box.canSend).toBe(true);
        expect(box.stop).toBeUndefined();
        box.send();
        expect(held()).toBe("");
        await vi.waitFor(() => expect(api.sessionSend).toHaveBeenCalledTimes(1));
        expect(vi.mocked(api.sessionSend).mock.calls[0]?.slice(0, 2)).toEqual([ID, "Go on."]);
        expect(api.sessionEnqueue).not.toHaveBeenCalled();
    });

    it("queues while the agent works, which it can stop meanwhile", async () => {
        const box = boxHolding("Then this.", touch, "working");
        expect(box.busy).toBe(true);
        box.stop?.();
        expect(api.sessionInterrupt).toHaveBeenCalledExactlyOnceWith(ID);
        box.send();
        await vi.waitFor(() => expect(api.sessionEnqueue).toHaveBeenCalledTimes(1));
        expect(api.sessionSend).not.toHaveBeenCalled();
    });

    it("sends nothing while it is empty", () => {
        const box = boxHolding("  ", touch);
        expect(box.canSend).toBe(false);
        box.send();
        expect(held()).toBe("  ");
        expect(api.sessionSend).not.toHaveBeenCalled();
    });

    it("sends nothing while photos are being made for it, words or none", () => {
        for (const text of ["Look at these.", ""]) {
            const box = boxHolding(text, touch, "idle", { making: [{ id: 1 }] });
            expect([box.canSend, box.making]).toEqual([false, true]);
            box.send();
            box.send(true);
            expect(held()).toBe(text);
            expect(useStore.getState().drafts[ID]?.making).toEqual([{ id: 1 }]);
        }
        expect(api.sessionSend).not.toHaveBeenCalled();
    });

    it("has a message back that could not be sent", async () => {
        vi.mocked(api.sessionSend).mockRejectedValue(new Error("no connection"));
        boxHolding("Keep me.", touch).send();
        await vi.waitFor(() => expect(held()).toBe("Keep me."));
    });
});

describe("a message that could not be sent, with another written since", () => {
    async function failedWhileWriting(touch: boolean): Promise<string> {
        let fail = (_error: Error) => {};
        vi.mocked(api.sessionSend).mockImplementation(
            () => new Promise((_resolve, reject) => (fail = reject)),
        );
        boxHolding("First.", touch).send();
        await vi.waitFor(() => expect(api.sessionSend).toHaveBeenCalled());
        useStore.getState().editDraft(ID, { text: "Second." });
        fail(new Error("no connection"));
        await vi.waitFor(() => expect(useStore.getState().problem).toContain("no connection"));
        return held();
    }

    beforeEach(() => useStore.setState({ problem: null }));

    it("comes back before it on the phone, where both are kept", async () => {
        expect(await failedWhileWriting(true)).toBe("First.\n\nSecond.");
    });

    it("leaves the desktop's box as it is", async () => {
        expect(await failedWhileWriting(false)).toBe("Second.");
    });
});

describe("a message the Mac did not say whether it got", () => {
    beforeEach(() => {
        useStore.setState({ problem: null });
        useLostMessages.setState({ [ID]: [] });
        vi.spyOn(api, "sessionQueue").mockReturnValue(new Promise(() => undefined));
        vi.spyOn(api, "sessionEvents").mockReturnValue(new Promise(() => undefined));
    });
    afterEach(() => useStore.getState().editDraft(ID, NO_DRAFT));

    it("is looked up on the phone, which says so in the box alone", async () => {
        vi.mocked(api.sessionSend).mockRejectedValue(new AnswerLost());
        boxHolding("Keep me.", true).send();
        await vi.waitFor(() => expect(held()).toBe("Keep me."));
        expect(knownOf(useLostMessages.getState()[ID])).toBe("asked");
        expect(useStore.getState().problem).toBeNull();
    });

    it("is said as anything else that went wrong on the desktop", async () => {
        vi.mocked(api.sessionSend).mockRejectedValue(new AnswerLost());
        boxHolding("Keep me.", false).send();
        await vi.waitFor(() => expect(held()).toBe("Keep me."));
        expect(knownOf(useLostMessages.getState()[ID])).toBeNull();
        expect(useStore.getState().problem).toContain("did not say whether it got this");
    });

    it("was not sent where it was a picture of it that got lost", async () => {
        vi.spyOn(api, "sessionImagesKeep").mockRejectedValue(new AnswerLost());
        const image = { key: 1, data: "aa", mediaType: "image/png" } as unknown as PastedImage;
        for (const touch of [true, false]) {
            useStore.setState({ problem: null });
            boxHolding("Look.", touch, "idle", { images: [image] }).send();
            await vi.waitFor(() => expect(held()).toBe("Look."));
            expect(knownOf(useLostMessages.getState()[ID])).toBeNull();
            expect(useStore.getState().problem).toMatch(/^Not sent: .* the pictures\.$/);
        }
        expect(api.sessionSend).not.toHaveBeenCalled();
    });
});

describe("a message the Mac is asked after", () => {
    /** Has the Mac asked after the message under way. */
    let lose: () => void;
    let settle: { done: () => void; failed: (error: unknown) => void };
    const known = () => knownOf(useLostMessages.getState()[ID]);

    beforeEach(() => {
        useStore.setState({ problem: null, selectedSessionId: ID });
        useLostMessages.setState({ [ID]: [] });
        const whenSought: RemoteLink["whenSought"] = (_call, told) => {
            lose = told;
        };
        api.remote = { whenSought, whenNamed: vi.fn() } as unknown as RemoteLink;
        vi.spyOn(api, "sessionQueue").mockReturnValue(new Promise(() => undefined));
        vi.spyOn(api, "sessionEvents").mockReturnValue(new Promise(() => undefined));
        vi.mocked(api.sessionSend).mockImplementation(
            () =>
                new Promise<void>((done, failed) => {
                    settle = { done, failed };
                }),
        );
    });
    afterEach(() => {
        delete api.remote;
        useStore.getState().editDraft(ID, NO_DRAFT);
        useStore.setState({ selectedSessionId: null });
    });

    /** Sends `text` from the phone's box, or the desktop's, and loses its answer. */
    async function sought(text: string, touch = true) {
        boxHolding(text, touch).send();
        await vi.waitFor(() => expect(api.sessionSend).toHaveBeenCalledTimes(1));
        expect(held()).toBe("");
        lose();
    }
    const soon = () => new Promise((done) => setTimeout(done, 0));

    it("is back in the phone's box at once, and leaves it where the Mac got it", async () => {
        await sought("Keep me.");
        expect([held(), known()]).toEqual(["Keep me.", "sought"]);
        settle.done();
        await soon();
        expect([held(), known()]).toEqual(["", null]);
        // Nor was anything read again for it, which would have said that it is missing before.
        expect(api.sessionQueue).not.toHaveBeenCalled();
        expect(useStore.getState().problem).toBeNull();
    });

    it("stays where it was written on meanwhile, and is said to be there", async () => {
        for (const now of ["Keep me, please.", "Something else."]) {
            vi.mocked(api.sessionSend).mockClear();
            await sought("Keep me.");
            useStore.getState().editDraft(ID, { text: now });
            settle.done();
            await soon();
            expect([held(), known()]).toEqual([now, "there"]);
            expect(api.sessionSend).toHaveBeenCalledTimes(1);
        }
    });

    it("leaves what was written beside it", async () => {
        await sought("Keep me.");
        useStore.getState().editDraft(ID, { text: "Keep me.\n\nAnd this." });
        settle.done();
        await soon();
        expect([held(), known()]).toEqual(["And this.", null]);
    });

    it("stays where the Mac did not get it, which the box says, and else the page", async () => {
        const error = new NotSent("Not sent: the Mac did not get this.");
        await sought("Keep me.");
        settle.failed(error);
        await soon();
        expect([held(), known()]).toEqual(["Keep me.", "not_done"]);
        expect(useStore.getState().problem).toBeNull();
        expect(api.sessionSend).toHaveBeenCalledTimes(1);
        // Sent again by hand, nothing is said of it any more.
        vi.mocked(api.sessionSend).mockClear();
        await sought("Keep me.");
        expect(known()).toBe("sought");
        useStore.setState({ selectedSessionId: 1 });
        settle.failed(error);
        await soon();
        expect([held(), known()]).toEqual(["Keep me.", "not_done"]);
        expect(useStore.getState().problem).toBe("Not sent: the Mac did not get this.");
    });

    it("stays with the Mac's words where it was refused", async () => {
        await sought("Keep me.");
        settle.failed("the agent is gone");
        await soon();
        expect([held(), known()]).toEqual(["Keep me.", null]);
        expect(useStore.getState().problem).toContain("the agent is gone");
    });

    it("is looked up only once the Mac could not say", async () => {
        await sought("Keep me.");
        expect(api.sessionQueue).not.toHaveBeenCalled();
        settle.failed(new AnswerLost());
        await vi.waitFor(() => expect(api.sessionQueue).toHaveBeenCalledTimes(1));
        // Once, and not a second time beside itself.
        expect([held(), known()]).toEqual(["Keep me.", "asked"]);
        expect(isGot(useLostMessages.getState()[ID])).toBe(false);
        expect(useStore.getState().problem).toBeNull();
    });

    describe("where the Mac got it and no longer knows what came of it", () => {
        /** What the Mac holds by then, and that its answer to the message is gone. */
        async function gone(events: AgentEvent[], queue: QueuedMessage[]) {
            vi.spyOn(api, "sessionQueue").mockResolvedValue(queue);
            vi.spyOn(api, "sessionEvents").mockResolvedValue({ events, upto: events.length });
            settle.failed(new AnswerGone());
            await soon();
        }
        const said: AgentEvent = { type: "user_message", text: "Keep me." };
        const waits = { id: 9, text: "Keep me." } as QueuedMessage;

        beforeEach(() => useStore.setState({ panes: [ID], queues: { [ID]: [] } }));
        afterEach(() => useStore.setState({ panes: [], queues: {} }));

        it.each([
            ["the conversation", [said], []],
            ["the queue", [], [waits]],
        ])("leaves the phone's box where %s has it", async (_, events, queue) => {
            await sought("Keep me.");
            await gone(events, queue);
            await vi.waitFor(() => expect([held(), known()]).toEqual(["", null]));
            expect(useStore.getState().problem).toBeNull();
        });

        it("stays in the phone's box where it was refused, to be sent again by hand", async () => {
            await sought("Keep me.");
            await gone([], []);
            await vi.waitFor(() => expect(known()).toBe("missing"));
            expect(held()).toBe("Keep me.");
            expect(api.sessionSend).toHaveBeenCalledTimes(1);
        });

        it("is looked up too where the Mac said so right away", async () => {
            boxHolding("Keep me.", true).send();
            await vi.waitFor(() => expect(api.sessionSend).toHaveBeenCalledTimes(1));
            settle.failed(new AnswerGone());
            await soon();
            expect([held(), known()]).toEqual(["Keep me.", "asked"]);
            expect(isGot(useLostMessages.getState()[ID])).toBe(true);
        });

        it("is back in the full window's box, with that, beside what was typed since", async () => {
            await sought("Keep me.", false);
            settle.failed(new AnswerGone());
            await soon();
            expect([held(), known()]).toEqual(["Keep me.", null]);
            expect(useStore.getState().problem).toBe(String(new AnswerGone()));
            vi.mocked(api.sessionSend).mockClear();
            await sought("Keep me.", false);
            useStore.getState().editDraft(ID, { text: "Then this." });
            settle.failed(new AnswerGone());
            await soon();
            expect(held()).toBe("Keep me.\n\nThen this.");
        });
    });

    it("is nobody's concern once it was taken out of the box by hand", async () => {
        for (const error of [null, "refused", new NotSent(), new AnswerLost()]) {
            vi.mocked(api.sessionSend).mockClear();
            await sought("Keep me.");
            useStore.getState().editDraft(ID, NO_DRAFT);
            if (error === null) {
                settle.done();
            } else {
                settle.failed(error);
            }
            await soon();
            expect([held(), known()]).toEqual(["", null]);
        }
        expect(useStore.getState().problem).toBeNull();
        expect(api.sessionQueue).not.toHaveBeenCalled();
    });

    it("is waited for in the desktop's window, whose box says nothing of it", async () => {
        await sought("Keep me.", false);
        expect([held(), known()]).toEqual(["", null]);
        settle.failed(new NotSent("Not sent: the Mac did not get this."));
        await soon();
        expect([held(), known()]).toEqual(["Keep me.", null]);
        expect(useStore.getState().problem).toBe("Not sent: the Mac did not get this.");
    });
});

describe("a command that opens something of the desktop's window", () => {
    const rewind = { name: "rewind", kind: "choice" } as SlashCommand;
    const compact = { name: "compact", kind: "prompt" } as SlashCommand;

    it("is the side question, with or without words, and a choice alone", () => {
        const commands = [rewind, compact];
        expect(choiceTyped(draft("/btw"), commands)).toBe("btw");
        expect(choiceTyped(draft("/btw what is this?"), commands)).toBe("btw");
        expect(choiceTyped(draft("/rewind"), commands)).toBe("rewind");
        expect(choiceTyped(draft("/rewind and more"), commands)).toBeNull();
        expect(choiceTyped(draft("/compact"), commands)).toBeNull();
        expect(choiceTyped(draft("by the way"), commands)).toBeNull();
    });

    it("stays in the phone's box as typed, and is not sent", () => {
        const box = boxHolding("/btw what is this?", true);
        expect(box.leftToMac).toBe("btw");
        box.send();
        expect(held()).toBe("/btw what is this?");
        expect(api.sessionSend).not.toHaveBeenCalled();
        expect(useStore.getState().sideChats[ID]).toBeUndefined();
    });

    it("opens on the desktop, as ever", () => {
        vi.stubGlobal("requestAnimationFrame", vi.fn());
        const box = boxHolding("/btw", false);
        expect(box.leftToMac).toBeNull();
        box.send();
        expect(held()).toBe("");
        expect(useStore.getState().sideChats[ID]).toBeDefined();
    });
});
