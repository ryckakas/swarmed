import { createElement, type ReactElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { AgentEvent, QueuedMessage, Session, Task } from "../api/types";
import { isOpenRequest, openRequests } from "../pending";
import { useStore } from "../store";
import { toItems } from "../transcript";
import { HelperView } from "./HelperView";
import { MessageQueue } from "./MessageQueue";
import { Request } from "./Request";
import { SetupPanel } from "./SetupPanel";
import { Transcript } from "./Transcript";
import { Touch } from "./touch";

const ID = 7;

/** `part` as it is first drawn, under a finger or in the desktop's window. */
function drawn(part: ReactElement, touch: boolean): string {
    return renderToStaticMarkup(createElement(Touch, { value: touch }, part));
}

const EVENTS: AgentEvent[] = [
    { type: "user_message", text: "Tidy up." },
    { type: "text", text: "First I remove the old build." },
    {
        type: "permission_request",
        request_id: "r1",
        tool_name: "Bash",
        input: { command: "rm -r build" },
        description: null,
    },
];

describe("what an agent asks", () => {
    const transcript = { sessionId: ID, place: "7", working: false, sendsToBackground: false };

    it("stands in the desktop's transcript", () => {
        const html = drawn(createElement(Transcript, { ...transcript, events: EVENTS }), false);
        expect(html).toContain("First I remove the old build.");
        expect(html).toContain("Allow Bash?");
        expect(html).not.toContain("request-safe");
    });

    it("is left out of a transcript given the items without it, which its owner docks", () => {
        const items = toItems(EVENTS);
        const said = items.filter((item) => !isOpenRequest(item));
        const html = drawn(
            createElement(Transcript, { ...transcript, events: EVENTS, items: said }),
            true,
        );
        expect(html).toContain("First I remove the old build.");
        expect(html).not.toContain("Allow Bash?");
        expect(openRequests(items)).toHaveLength(1);
    });

    it("holds back a press in its first moment under a finger, whoever draws it", () => {
        const [item] = openRequests(toItems(EVENTS));
        if (item === undefined) {
            throw new Error("nothing is asked");
        }
        const request = createElement(Request, { item, sessionId: ID });
        expect(drawn(request, true)).toMatch(/^<div class="request-safe">.*Allow Bash\?/);
        expect(drawn(request, false)).toMatch(/^<section class="permission"/);
    });
});

describe("a waiting message", () => {
    /** The queue of an agent at work holding `messages`; the store as in `useMessageBox.test.ts`. */
    function queueOf(messages: QueuedMessage[], touch: boolean): string {
        const initial = useStore.getInitialState();
        const before = initial.queues;
        initial.queues = { [ID]: messages };
        try {
            const queue = { sessionId: ID, busy: true, hearsMidTurn: true };
            return drawn(createElement(MessageQueue, queue), touch);
        } finally {
            initial.queues = before;
        }
    }
    const typed: QueuedMessage = { id: 1, text: "Then run the tests." };

    it("names what can be done with it under a finger, where no icon is explained", () => {
        const html = queueOf([typed], true);
        for (const label of ["Take back", "Tell now", "Stop and send"]) {
            expect(html).toContain(`>${label}</button>`);
        }
        expect(html).not.toContain("Edit this message");
    });

    it("is opened by its words on the desktop, as ever", () => {
        const html = queueOf([typed], false);
        expect(html).toContain("Edit this message");
        expect(html).not.toContain("Take back");
    });
});

describe("what the phone screens leave out", () => {
    const task = {
        id: 1,
        name: "tidy",
        sessions: [],
        setup: "failed",
        setup_reason: "npm ci failed",
        setting_up: null,
    } as unknown as Task;

    it("says where a task whose setup failed is removed, and keeps what can be done there", () => {
        const panel = createElement(SetupPanel, { project: "shop", task });
        const html = drawn(panel, true);
        expect(html).toContain("The task can be removed in Swarmed on the Mac.");
        expect(html).not.toContain("Remove task");
        expect(html).toContain("Run setup again");
        expect(html).toContain("Show log");
        const desktop = drawn(panel, false);
        expect(desktop).toContain("Remove task");
        expect(desktop).not.toContain("on the Mac");
    });

    it("says of a helper where its terminal is, never to answer it in this place", () => {
        const session = { id: 14, parent: 3, interactive: true } as Session;
        const helper = (events: AgentEvent[]) =>
            drawn(createElement(HelperView, { session, events }), true);
        expect(helper([])).toContain("Answer its prompts there.");
        expect(helper([])).not.toContain("Answer its prompts here");
        const ended = helper([{ type: "exited", code: 0, stderr: "" }]);
        expect(ended).toContain("has ended. What it showed is in");
    });
});
