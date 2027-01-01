import { createElement, type ReactNode, useState } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { LINK_UP, type LinkStanding, type RemoteLink } from "../api/client";
import { sampleProjects } from "../api/mock";
import type { AgentEvent, Session } from "../api/types";
import { MessageQueue } from "../components/MessageQueue";
import { HostAway } from "../components/NeedsHost";
import { LOST_SAID, Request } from "../components/Request";
import { Touch } from "../components/touch";
import { type Known, useLostMessages } from "../lostMessages";
import { type AnswerGoing, openRequests } from "../pending";
import { useStore } from "../store";
import { toItems } from "../transcript";
import { wordsFor } from "../wording";
import { Conversation, useLastRead } from "./Conversation";
import { LinkLine } from "./LinkLine";
import { GOT_SAID } from "./MessageBox";
import { Sheet, SheetRoom } from "./Sheet";
import { NewTitle, SnoozeUntil, Tidy } from "./Tidy";

// A portal cannot be drawn without a page: what a sheet holds is drawn where it stands.
vi.mock("react-dom", () => ({ createPortal: (children: ReactNode) => children }));
vi.mock("./useFocusBack", () => ({ useFocusBack: () => undefined }));

// Every part of the phone screens, as text.
const sources = import.meta.glob<string>("./*.tsx", {
    query: "?raw",
    import: "default",
    eager: true,
});

/** How many buttons of each file work without the Mac, and so stand in no `NeedsHost`: and why. */
const NEED_NO_HOST: Record<string, [number, string]> = {
    "./AddPhotos.tsx": [
        3,
        "opens the sheet for photos, or in it the browser's own chooser: they are kept in here",
    ],
    "./Changes.tsx": [1, "opens a file, which says itself what it could not load"],
    "./ClosedSessions.tsx": [1, "opens the sheet of a closed session, which has its own"],
    "./CommentPanel.tsx": [2, "goes to the line beside, or closes the panel: it is kept in here"],
    "./CommentsSheet.tsx": [2, "goes to a comment, or drops comments, which are kept in here"],
    "./Conversation.tsx": [
        3,
        "leads back to the list, opens the sheet of its session, or goes to its other tab",
    ],
    "./Dock.tsx": [1, "goes from one request to the next, each a `Request`, which has its own"],
    "./FileLines.tsx": [2, "picks a line, or shows the newer diff, which is read already"],
    "./FilePage.tsx": [1, "closes the file"],
    "./Folds.tsx": [2, "folds what is under a name, or what is put aside"],
    "./LinkLine.tsx": [2, "tries the link itself, or has the phone app show its own screen"],
    "./Menu.tsx": [2, "opens a sheet, and in it the full window"],
    "./MessageBox.tsx": [1, "puts the agent's suggestion into the box, to be sent from there"],
    "./Needs.tsx": [1, "closes what lies over the conversation, to what the agent asks"],
    "./New.tsx": [
        4,
        "chooses what to start, which is kept in here, or opens what was started. Start itself has one",
    ],
    "./NewSheet.tsx": [3, "chooses what to start with, which is kept in here"],
    "./NextStrip.tsx": [1, "opens a conversation, which says itself what it could not load"],
    "./ReviewFoot.tsx": [1, "opens the sheet of all comments, which are kept in here"],
    "./Search.tsx": [
        2,
        "clears the field, or is a result, which is off by itself where the Mac has to reopen it first",
    ],
    "./SessionRow.tsx": [1, "opens a conversation"],
    "./ShareSheet.tsx": [
        6,
        "chooses the message for what another app shared, or drops it: all of it is kept in here",
    ],
    "./Sheet.tsx": [2, "closes the sheet, or is a row of one, which has its own"],
    "./Tidy.tsx": [1, "is each row of a `Sheet`, which has its own"],
    "./TaskList.tsx": [
        2,
        "goes to New for a task, which says itself what it can do, or has the phone app show its own screen",
    ],
    "./ViewHead.tsx": [1, "closes the view, or the app"],
    "./WaitingCard.tsx": [
        2,
        "opens a conversation: by the card's name, or by what stands under it",
    ],
    "./WaitingList.tsx": [1, "brings what came meanwhile into the list"],
    "./tabs.tsx": [1, "goes to another tab"],
};

/**
 * How many buttons of each of `files` stand in no `NeedsHost` there, a part that is a button
 * counted as one. A file with none is left out.
 */
function strays(files: Readonly<Record<string, string>>): Record<string, number> {
    const counts = Object.entries(files).map(([key, text]): [string, number] => {
        let inside = 0;
        let count = 0;
        for (const [tag] of text.matchAll(/<\/?NeedsHost\b|<(?:button|TryAgain|SheetRow)\b/g)) {
            if (tag === "<NeedsHost") {
                inside += 1;
            } else if (tag === "</NeedsHost") {
                inside -= 1;
            } else if (inside === 0) {
                count += 1;
            }
        }
        expect(inside, `every <NeedsHost> of ${key} ends`).toBe(0);
        return [key, count];
    });
    return Object.fromEntries(counts.filter(([, count]) => count > 0));
}

describe("the buttons of the phone screens", () => {
    it("each need the Mac and stand in NeedsHost, or are known to need none", () => {
        const known = Object.entries(NEED_NO_HOST).map(([key, [count]]) => [key, count]);
        expect(strays(sources)).toEqual(Object.fromEntries(known));
    });

    it("are caught where one is forgotten, also beside others that were not", () => {
        const one = "<NeedsHost>\n<button\n    onClick={stop}>Stop</button>\n</NeedsHost>";
        const forgotten = '<button type="button" onClick={() => void api.taskFinish()}>';
        expect(
            strays({
                "./New.tsx": forgotten,
                "./Fine.tsx": one,
                "./Both.tsx": `${one}${forgotten}<TryAgain onTry={again} />${one}`,
                "./Words.tsx": "<p>No button here.</p>",
            }),
        ).toEqual({ "./New.tsx": 1, "./Both.tsx": 2 });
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

const QUESTIONS = [
    {
        question: "Which model?",
        header: "Model",
        multiSelect: false,
        options: [
            { label: "Large", description: "" },
            { label: "Small", description: "" },
        ],
    },
    {
        question: "How hard should it think?",
        header: "Effort",
        multiSelect: false,
        options: [{ label: "High", description: "" }],
    },
];

/** Questions of a command the user sent. */
const CHOOSES: AgentEvent[] = [
    {
        type: "command_asked",
        request_id: "model-1",
        command: "model",
        questions: QUESTIONS,
    } as unknown as AgentEvent,
];

/** The same, asked by the agent. */
const WONDERS: AgentEvent[] = [
    {
        type: "permission_request",
        request_id: "ask-1",
        tool_name: "AskUserQuestion",
        input: { questions: QUESTIONS },
        description: null,
    },
];

const WANTS_SECRET: AgentEvent[] = [
    {
        type: "config_proposed",
        request_id: "secret-1",
        title: "Keep a secret?",
        detail: "To publish.",
        secret: "TOKEN",
    } as unknown as AgentEvent,
];

/** What `events` leave open, as drawn in a conversation or on a card. */
function requestOf(events: AgentEvent[], onCard = false): ReactNode {
    const [item] = openRequests(toItems(events));
    if (item === undefined) {
        throw new Error("nothing is asked");
    }
    return createElement(Request, { item, sessionId: SESSION, onCard });
}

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

/** The words that stand between the tags of `html`, without the names of keys and what is unseen. */
function wordsIn(html: string): string {
    let said = "";
    let key = false;
    const seen = html.replace(/<span data-said="false">[^<]*<\/span>/g, "");
    for (const { 1: tag, 2: words } of seen.matchAll(/<(\/?\w+)[^>]*>|([^<]+)/g)) {
        if (tag === "kbd" || tag === "/kbd") {
            key = tag === "kbd";
        } else if (words !== undefined && !key) {
            said += words;
        }
    }
    return said.trim();
}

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
        found.push(
            label ?? wordsIn(html.slice(index + tag.length, html.indexOf(`</${name}>`, index))),
        );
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

    it("turn off all of a question but the field for one's own answer, which keeps the keyboard", () => {
        for (const asks of [CHOOSES, WONDERS]) {
            initial.events = { [SESSION]: asks };
            const question = requestOf(asks);
            expect(pressable(drawn(question, LINK_UP))).toEqual([
                "1Model",
                "2Effort",
                "Large",
                "Small",
                "An answer of your own",
                "Skip this question",
                "Skip all",
            ]);
            expect(pressable(drawn(question, DOWN))).toEqual(["An answer of your own"]);
            // Nor does the rest come on before its session was read again.
            initial.events = {};
            expect(pressable(drawn(question, LINK_UP))).toEqual(["An answer of your own"]);
        }
    });

    it("turn off all of a secret but the field for its value", () => {
        initial.events = { [SESSION]: WANTS_SECRET };
        const secret = requestOf(WANTS_SECRET);
        expect(pressable(drawn(secret, LINK_UP))).toEqual(["Value of TOKEN", "Decline"]);
        expect(pressable(drawn(secret, DOWN))).toEqual(["Value of TOKEN"]);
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

    it("leave photos to be added and taken off", () => {
        initial.events = { [SESSION]: [] };
        const photo = { id: 1, step: 0, size: { width: 4, height: 3 } };
        const images = [{ key: 1, format: "jpeg" as const, data: "/9j/", photo }];
        initial.drafts = { [SESSION]: { text: "", files: [], images, making: [{ id: 2 }] } };
        const on = pressable(drawn(conversation(), DOWN));
        expect(on).toContain("Add photos");
        expect(on.filter((one) => one === "Remove photo")).toHaveLength(2);
    });

    it("have Send off and in sight while photos are made, though the agent works", () => {
        initial.events = { [SESSION]: [] };
        const send = (making: { id: number }[]) => {
            initial.drafts = { [SESSION]: { text: "", files: [], images: [], making } };
            const html = drawn(conversation(), LINK_UP);
            return /<button[^>]*aria-label="Queue this message"[^>]*>/.exec(html)?.[0];
        };
        expect(send([])).toMatch(/disabled="".*data-alone="true"/);
        expect(send([{ id: 1 }])).toMatch(/disabled="".*data-alone="false"/);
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

    it("keep a request off once the link is up, until what it is drawn from was read again", () => {
        const [docked, onCard] = [requestOf(ASKS), requestOf(ASKS, true)];
        const on = () => [docked, onCard].map((one) => pressable(drawn(one, LINK_UP)).length > 0);
        expect(on()).toEqual([false, false]);
        // Read by the card that lies under the conversation, which may know better by now.
        initial.asked = { [SESSION]: { events: ASKS, upto: 1 } };
        expect(on()).toEqual([false, true]);
        initial.asked = {};
        initial.events = { [SESSION]: ASKS };
        expect(on()).toEqual([true, true]);
        expect(pressable(drawn(docked, LINK_UP))).toEqual(["Allow", "Deny"]);
    });

    it("say of an answer that got lost that it did, and take no second one until it is read", () => {
        initial.events = { [SESSION]: ASKS };
        initial.lostAnswers = { [SESSION]: ["r"], 9: ["r"] };
        // At once, before the line says anything, and in place of what it is off for otherwise.
        const html = drawn(conversation(), DOWN, false);
        expect(html).toMatch(/role="alert">The Mac did not say whether it got this\.</);
        expect(html).not.toContain("You can answer");
        initial.events = {};
        const request = requestOf(ASKS);
        expect(pressable(drawn(request, LINK_UP))).toEqual([]);
        // Another request of the session says nothing of it.
        initial.lostAnswers = { [SESSION]: ["other"] };
        expect(drawn(request, LINK_UP)).not.toContain("did not say");
    });

    describe("while the Mac is asked what came of an answer", () => {
        beforeEach(() => {
            api.remote = {} as RemoteLink;
        });
        afterEach(() => {
            delete api.remote;
        });
        const SITE: AgentEvent[] = [
            {
                type: "site_asked",
                request_id: "site-1",
                host: "docs.example",
                url: "https://docs.example/",
                tab: "t",
                local: false,
            },
        ];
        const RULE: AgentEvent[] = [
            { type: "config_proposed", request_id: "rule-1", title: "Keep a rule?", detail: "" },
        ];
        /** What the button that was pressed has the room of, and which of it it says. */
        const says = (html: string) =>
            [...html.matchAll(/<span data-on="(true|false)">([^<]+)</g)].map(([, on, words]) => [
                words,
                on === "true",
            ]);

        it.each([
            [ASKS, "r", "allow", "Allow", "Allowing…"],
            [ASKS, "r", "deny", "Deny", "Denying…"],
            [CHOOSES, "model-1", "send", "Send answers", "Sending…"],
            [WONDERS, "ask-1", "send", "Send answers", "Sending…"],
            [WANTS_SECRET, "secret-1", true, "Keep", "Keeping…"],
            [WANTS_SECRET, "secret-1", false, "Decline", "Declining…"],
            [RULE, "rule-1", true, "Accept", "Accepting…"],
            [RULE, "rule-1", false, "Decline", "Declining…"],
            [SITE, "site-1", "once", "Allow once", "Allowing…"],
            [SITE, "site-1", "refuse", "Refuse", "Refusing…"],
            [SITE, "site-1", "repository", "Always", "Allowing…"],
        ] as const)(
            "a request drawn anew says so, keeps its label's room and takes no press, %#",
            (asks, id, pressed, label, going) => {
                initial.events = { [SESSION]: [...asks] };
                initial.asked = { [SESSION]: { events: [...asks], upto: 1 } };
                for (const onCard of [false, true]) {
                    const request = requestOf([...asks], onCard);
                    const drawnAs = (is: AnswerGoing["is"], link = LINK_UP) => {
                        initial.answersGoing = { [SESSION]: { [id]: { pressed, is } } };
                        return drawn(request, link);
                    };
                    expect(says(drawnAs("sent"))).toEqual([
                        [label, false],
                        [going, true],
                        ["Checking…", false],
                    ]);
                    expect(says(drawnAs("sought"))).toEqual([
                        [label, false],
                        [going, false],
                        ["Checking…", true],
                    ]);
                    expect(pressable(drawnAs("sent"))).toEqual([]);
                    expect(pressable(drawnAs("sought"))).toEqual([]);
                    expect(pressable(drawnAs("done"))).toEqual([]);
                    // It was answered: when it can be is not what is to be said of it.
                    expect(drawnAs("sought", DOWN)).not.toContain("You can answer");
                    // Known not to be done, it says so itself, and can be answered again.
                    const undone = drawnAs("not_done");
                    expect(undone).toMatch(/role="alert">Not sent: the Mac did not get this\.</);
                    expect(says(undone)).toEqual([]);
                    expect(pressable(undone).length).toBeGreaterThan(0);
                    expect(drawnAs("not_done", DOWN)).toContain("You can answer");
                    initial.answersGoing = {};
                    expect(drawn(request, DOWN)).toContain("You can answer");
                    expect(pressable(drawn(request, LINK_UP)).length).toBeGreaterThan(0);
                }
            },
        );
    });

    it("say of a message that came back what is known of it, and send none while it is looked up", () => {
        initial.events = { [SESSION]: [] };
        initial.drafts = { [SESSION]: { text: "Go on", files: [], images: [] } };
        const lost = useLostMessages.getInitialState();
        const known = (as: Known, got = false) => {
            Object.assign(lost, { [SESSION]: [{ known: as, got }] });
            return drawn(conversation(), LINK_UP);
        };
        try {
            expect(known("sought")).toContain("Finding out whether the Mac got this…");
            expect(known("sought")).not.toContain(LOST_SAID);
            expect(pressable(known("sought"))).not.toContain("Queue this message");
            expect(known("not_done")).toContain("Not sent: the Mac did not get this.");
            expect(pressable(known("not_done"))).toContain("Queue this message");
            expect(known("asked")).toContain(LOST_SAID);
            expect(pressable(known("asked"))).not.toContain("Queue this message");
            expect(known("unsure")).toContain(LOST_SAID);
            expect(pressable(known("unsure"))).toContain("Queue this message");
            expect(known("missing")).not.toContain(LOST_SAID);
            // Said to be got, it is not said that the Mac did not say so.
            for (const as of ["asked", "unsure"] as const) {
                expect(known(as, true)).toContain(GOT_SAID);
                expect(known(as, true)).not.toContain(LOST_SAID);
            }
            expect(known("missing", true)).not.toContain(GOT_SAID);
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

    it("turn off all that tidies a session but the ways to type, and say why in its place", () => {
        // One whose task no pin keeps.
        initial.tidying = { open: 3 };
        const tidy = () =>
            createElement(SheetRoom, { value: {} as HTMLElement }, createElement(Tidy));
        const off = turnedOff(tidy);
        const { closeSession, terms } = wordsFor(undefined);
        const away = `Put this ${terms.task} away`;
        const names = ["Pin", "Snooze", "Rename", closeSession, away];
        expect(off.map((one) => names.find((name) => one.startsWith(name)))).toEqual(names);
        const html = drawn(tidy(), DOWN);
        expect(pressable(html)).toEqual(["Close"]);
        expect(html).toContain("You can do this when the Mac can be reached.");
        const asked = {
            session: session(),
            busy: false,
            run: () => Promise.resolve(),
            onDone: () => undefined,
        };
        const until = () => createElement(SnoozeUntil, asked);
        expect(pressable(drawn(until(), LINK_UP)).length).toBeGreaterThan(2);
        expect(pressable(drawn(until(), DOWN))).toHaveLength(1);
        const title = () => createElement(NewTitle, asked);
        expect(turnedOff(title)).toEqual(["Save"]);
        expect(pressable(drawn(title(), DOWN))).toHaveLength(1);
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
        const queue = createElement(MessageQueue, {
            sessionId: SESSION,
            busy: false,
            hearsMidTurn: false,
        });
        const asked = [ASKS, CHOOSES, WONDERS, WANTS_SECRET].map((events) => requestOf(events));
        for (const node of [...asked, queue]) {
            const html = drawn(node, DOWN, false, false);
            expect(html).not.toContain("fieldset");
            expect(pressable(html).length).toBeGreaterThan(1);
        }
    });
});
