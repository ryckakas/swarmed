import { createElement, type ReactNode, useState } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LINK_UP, type LinkStanding } from "../api/client";
import { sampleProjects } from "../api/mock";
import type { AgentEvent, Session } from "../api/types";
import { MessageQueue } from "../components/MessageQueue";
import { HostAway } from "../components/NeedsHost";
import { LOST_SAID, Request } from "../components/Request";
import { Touch } from "../components/touch";
import { type Known, useLostMessages } from "../lostMessages";
import { openRequests } from "../pending";
import { useStore } from "../store";
import { toItems } from "../transcript";
import { Conversation, useLastRead } from "./Conversation";
import { LinkLine } from "./LinkLine";
import { Sheet, SheetRoom } from "./Sheet";

// A portal cannot be drawn without a page: what a sheet holds is drawn where it stands.
vi.mock("react-dom", () => ({ createPortal: (children: ReactNode) => children }));
vi.mock("./useFocusBack", () => ({ useFocusBack: () => undefined }));

// Every part of the phone screens, as text.
const sources = import.meta.glob<string>("./*.tsx", {
    query: "?raw",
    import: "default",
    eager: true,
});

/** The parts with buttons that work without the Mac, each with what they do instead. */
const NEED_NO_HOST: Record<string, string> = {
    "./Conversation.tsx": "leads back to the list",
    "./Dock.tsx": "goes from one request to the next, each a `Request`, which has its own",
    "./LinkLine.tsx": "tries the link itself",
    "./Menu.tsx": "opens a sheet, and in it the full window",
    "./NextStrip.tsx": "opens a conversation, which says itself what it could not load",
    "./SessionRow.tsx": "opens a conversation",
    "./TaskList.tsx": "folds, and opens a conversation",
    "./WaitingList.tsx": "brings what came meanwhile into the list",
    "./tabs.tsx": "goes to another tab",
};

/** A button, or a part that is one. */
const BUTTON = /<(?:button|TryAgain)\b/;

/** The files with a button that neither know `NeedsHost` nor are known to need none. */
function strays(files: Readonly<Record<string, string>>): string[] {
    return Object.entries(files)
        .filter(([, text]) => BUTTON.test(text) && !/<NeedsHost\b/.test(text))
        .map(([key]) => key)
        .filter((key) => !(key in NEED_NO_HOST));
}

describe("the buttons of the phone screens", () => {
    it("each need the Mac and say so by NeedsHost, or are known to need none", () => {
        expect(strays(sources)).toEqual([]);
        // None that is gone, or that has it by now.
        for (const key of Object.keys(NEED_NO_HOST)) {
            expect(sources[key], key).toMatch(BUTTON);
            expect(sources[key], key).not.toMatch(/<NeedsHost\b/);
        }
    });

    it("are caught where a new file forgets to", () => {
        expect(
            strays({
                "./New.tsx": '<button type="button" onClick={() => void api.taskFinish()}>',
                "./Fine.tsx": "<NeedsHost>\n<button\n    onClick={stop}>",
                "./Words.tsx": "<p>No button here.</p>",
            }),
        ).toEqual(["./New.tsx"]);
    });
});

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };

const DOWN: LinkStanding = { up: false, kind: "silent", since: 1000, trying: false };

/** The sample's session at work, whose task is set up. */
const SESSION = 2;

const ASKS: AgentEvent[] = [
    { type: "text", text: "On it." },
    { type: "tool_use", id: "t", name: "Bash", input: { command: "ls" } },
    {
        type: "permission_request",
        request_id: "r",
        tool_name: "Bash",
        input: { command: "ls" },
        description: null,
    },
];

const CHOOSES: AgentEvent[] = [
    {
        type: "command_asked",
        request_id: "model-1",
        command: "model",
        questions: [
            {
                question: "Which model?",
                header: "Model",
                multiSelect: false,
                options: [
                    { label: "Large", description: "" },
                    { label: "Small", description: "" },
                ],
            },
        ],
    } as unknown as AgentEvent,
];

function session(): Session {
    const all = initial.projects.flatMap(({ tasks }) => tasks.flatMap(({ sessions }) => sessions));
    const found = all.find(({ id }) => id === SESSION);
    if (!found) {
        throw new Error("the sample has no such session");
    }
    return found;
}

/** `node` as drawn with the link as `link`, and whether the screens say it is away. */
function drawn(node: ReactNode, link: LinkStanding, away = !link.up, touch = true): string {
    initial.link = link;
    return renderToStaticMarkup(
        createElement(Touch, { value: touch }, createElement(HostAway, { value: away }, node)),
    );
}

/** Has a conversation's events go, as they do with each new link, and says what is kept of them. */
function Reads() {
    const [events, setEvents] = useState<AgentEvent[] | undefined>(ASKS);
    const kept = useLastRead(events);
    if (events) {
        setEvents(undefined);
    }
    return `${events === undefined} ${kept === ASKS}`;
}

const conversation = () => createElement(Conversation, { session: session(), onBack: () => null });

/** What a finger can press or type in, in the order drawn, by its label or its words. */
function pressable(html: string): string[] {
    const found: string[] = [];
    const fieldsets: boolean[] = [];
    const tags = /<(\/?)(fieldset|button|textarea|input)\b([^>]*)>/g;
    for (const { 0: tag, 1: ends, 2: name, 3: attributes = "", index } of html.matchAll(tags)) {
        if (name === "fieldset") {
            ends ? fieldsets.pop() : fieldsets.push(/\bdisabled=""/.test(attributes));
            continue;
        }
        if (ends || fieldsets.includes(true) || /\bdisabled=""/.test(attributes)) {
            continue;
        }
        const label = /aria-label="([^"]*)"/.exec(attributes)?.[1];
        const words = html.slice(index + tag.length, html.indexOf(`</${name}>`, index));
        found.push(label ?? words.replaceAll(/<kbd.*?<\/kbd>|<[^>]*>/g, "").trim());
    }
    return found;
}

/** What `node` has that can be pressed with the link up, and no longer once it is down. */
function turnedOff(node: () => ReactNode): string[] {
    const without = pressable(drawn(node(), DOWN));
    return pressable(drawn(node(), LINK_UP)).filter((one) => !without.includes(one));
}

describe("the phone screens while the Mac cannot be reached", () => {
    beforeEach(() => {
        initial.projects = sampleProjects();
        initial.snoozeNow = Date.now();
    });
    afterEach(() => {
        Object.assign(initial, before);
    });

    it("turn off the answers to a request, and Stop, and leave the rest on", () => {
        initial.events = { [SESSION]: ASKS };
        expect(turnedOff(conversation)).toEqual(["Allow", "Deny", "Stop"]);
        const on = pressable(drawn(conversation(), DOWN));
        expect(on).toContain("Back to the list");
        expect(on).toContain("Message");
    });

    it("turn off a question's options and its own answer", () => {
        initial.events = { [SESSION]: CHOOSES };
        const off = turnedOff(conversation);
        expect(off.some((one) => one.includes("Large"))).toBe(true);
        expect(off.some((one) => one.includes("Small"))).toBe(true);
        const [item] = openRequests(toItems(CHOOSES));
        const request = item && createElement(Request, { item, sessionId: SESSION });
        expect(pressable(drawn(request, DOWN))).toEqual([]);
    });

    it("say why at the top of a request, and then not in the box under it as well", () => {
        initial.events = { [SESSION]: ASKS };
        const html = drawn(conversation(), DOWN);
        const why = html.indexOf("You can answer when the Mac can be reached.");
        expect(why).toBeGreaterThan(0);
        expect(why).toBeLessThan(html.indexOf("Allow"));
        expect(html).not.toContain("You can send when");
    });

    it("keep what was typed, turn off Send, and say why over the words", () => {
        initial.events = { [SESSION]: [{ type: "text", text: "Done." }] };
        initial.drafts = { [SESSION]: { text: "Go on", files: [], images: [] } };
        expect(turnedOff(conversation)).toContain("Queue this message");
        const html = drawn(conversation(), DOWN);
        expect(pressable(html)).toContain("Message");
        expect(html).toMatch(/You can send when the Mac can be reached\..*>Go on<\/textarea>/);
    });

    it("turn off the queue's buttons, and say why over the queue, which so stays in place", () => {
        initial.events = { [SESSION]: [] };
        initial.queues = { [SESSION]: [{ id: 5, text: "Then the docs" }] };
        const off = turnedOff(conversation);
        expect(off).toContain("Take back");
        const html = drawn(conversation(), DOWN);
        expect(html.match(/You can send when/g)).toHaveLength(1);
        expect(html.indexOf("You can send when")).toBeLessThan(html.indexOf("Then the docs"));
    });

    it("turn off a setup's buttons but not its log", () => {
        const { id } = session();
        initial.projects = sampleProjects().map((project) => ({
            ...project,
            tasks: project.tasks.map((task) =>
                task.sessions.some((one) => one.id === id)
                    ? { ...task, setup: "failed" as const }
                    : task,
            ),
        }));
        initial.events = { [SESSION]: [] };
        expect(turnedOff(conversation)).toContain("Run setup again");
        expect(pressable(drawn(conversation(), DOWN))).toContain("Show log");
    });

    it("turn them off at once, before they say so", () => {
        initial.events = { [SESSION]: ASKS };
        const html = drawn(conversation(), DOWN, false);
        expect(pressable(html)).not.toContain("Allow");
        expect(html).not.toContain("can be reached");
    });

    it("keep a request off once the link is up, until what its session asks was read again", () => {
        const [item] = openRequests(toItems(ASKS));
        const request = item && createElement(Request, { item, sessionId: SESSION });
        expect(pressable(drawn(request, LINK_UP))).toEqual([]);
        initial.asked = { [SESSION]: { events: ASKS, upto: 1 } };
        expect(pressable(drawn(request, LINK_UP))).toEqual(["Allow", "Deny"]);
        initial.asked = {};
        initial.events = { [SESSION]: ASKS };
        expect(pressable(drawn(request, LINK_UP))).toEqual(["Allow", "Deny"]);
    });

    it("say of an answer that got lost that it did, and take no second one until it is read", () => {
        initial.events = { [SESSION]: ASKS };
        initial.lostAnswers = { [SESSION]: ["r"], 9: ["r"] };
        // At once, before the line says anything, and in place of what it is off for otherwise.
        const html = drawn(conversation(), DOWN, false);
        expect(html).toMatch(/role="alert">The Mac did not say whether it got this\.</);
        expect(html).not.toContain("You can answer");
        initial.events = {};
        const [item] = openRequests(toItems(ASKS));
        const request = item && createElement(Request, { item, sessionId: SESSION });
        expect(pressable(drawn(request, LINK_UP))).toEqual([]);
        // Another request of the session says nothing of it.
        initial.lostAnswers = { [SESSION]: ["other"] };
        expect(drawn(request, LINK_UP)).not.toContain("did not say");
    });

    it("say of a message that came back what is known of it, and send none while it is looked up", () => {
        initial.events = { [SESSION]: [] };
        initial.drafts = { [SESSION]: { text: "Go on", files: [], images: [] } };
        const lost = useLostMessages.getInitialState();
        const known = (as: Known) => {
            Object.assign(lost, { [SESSION]: [{ known: as }] });
            return drawn(conversation(), LINK_UP);
        };
        try {
            expect(known("asked")).toContain(LOST_SAID);
            expect(pressable(known("asked"))).not.toContain("Queue this message");
            expect(known("unsure")).toContain(LOST_SAID);
            expect(pressable(known("unsure"))).toContain("Queue this message");
            expect(known("missing")).not.toContain(LOST_SAID);
            expect(known("there")).toContain("The Mac got the message that came back here.");
        } finally {
            Object.assign(lost, { [SESSION]: undefined });
        }
    });

    it("say of a conversation never loaded that it was not, rather than that it loads", () => {
        expect(drawn(conversation(), DOWN)).toContain("This conversation was not loaded yet.");
        expect(drawn(conversation(), LINK_UP)).not.toContain("was not loaded yet");
    });

    it("keep the conversation read last while it is read again", () => {
        expect(renderToStaticMarkup(createElement(Reads))).toBe("true true");
    });

    it("turn off what a sheet holds and never its ×, and nothing in one that needs no Mac", () => {
        const sheet = (local: boolean) => {
            const children = createElement("button", { type: "button" }, "Finish the task");
            const held = { title: "Menu", onClose: () => undefined, local, children };
            return createElement(
                SheetRoom,
                { value: {} as HTMLElement },
                createElement(Sheet, held),
            );
        };
        expect(pressable(drawn(sheet(false), LINK_UP))).toEqual(["Close", "Finish the task"]);
        expect(pressable(drawn(sheet(false), DOWN))).toEqual(["Close"]);
        expect(pressable(drawn(sheet(true), DOWN))).toEqual(["Close", "Finish the task"]);
    });

    it("say which it is, the phone or the Mac, with a way to try that shows that it does", () => {
        const line = (link: Extract<LinkStanding, { up: false }>) =>
            drawn(
                createElement(LinkLine, { line: { says: "away", last: link, screen: "a" } }),
                link,
            );
        const silent = line({ ...DOWN, up: false, kind: "silent" });
        expect(silent).toContain("No answer from the Mac since");
        expect(silent).toContain('data-trying="false"');
        expect(pressable(silent)).toEqual(["Try againTrying…"]);
        expect(line({ ...DOWN, up: false, kind: "offline", trying: true })).toMatch(
            /The phone is offline\..*data-trying="true"/,
        );
    });

    it("have nothing of the sort in the desktop's window, whatever becomes of its link", () => {
        initial.events = { [SESSION]: ASKS };
        initial.queues = { [SESSION]: [{ id: 5, text: "Then the docs" }] };
        const [item] = openRequests(toItems(ASKS));
        const queue = createElement(MessageQueue, {
            sessionId: SESSION,
            busy: false,
            hearsMidTurn: false,
        });
        for (const node of [item && createElement(Request, { item, sessionId: SESSION }), queue]) {
            const html = drawn(node, DOWN, false, false);
            expect(html).not.toContain("fieldset");
            expect(pressable(html).length).toBeGreaterThan(1);
        }
    });
});
