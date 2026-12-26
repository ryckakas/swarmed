import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { editFromMessage, forkFromMessage } from "./actions";
import { api } from "./api";
import type { AgentEvent } from "./api/types";
import { NEVER_STORED, rowNumbers } from "./rowNumbers";
import { useStore, withEvent } from "./store";
import { type Item, toItems } from "./transcript";

const said = (text: string): AgentEvent => ({ type: "user_message", text });
const answered = (text: string): AgentEvent => ({ type: "text", text });
const writing = (text: string): AgentEvent => ({ type: "text_delta", text });
const context: AgentEvent = { type: "context_now", used: 1200 };
const compacting: AgentEvent = { type: "compacting", running: true };

/** What a window hears of a conversation with a rewind in it, in the order it comes. */
const HEARD: AgentEvent[] = [
    context,
    said("one"),
    writing("Fir"),
    context,
    writing("st."),
    answered("First."),
    { type: "view", id: "chart", title: null, html: "<p>1</p>", data: null },
    compacting,
    said("two"),
    context,
    answered("Second."),
    { type: "view", id: "chart", title: null, html: "", data: { n: 2 } },
    context,
    { type: "rewound", to: 1 },
    context,
    said("two again"),
    compacting,
    writing("Third."),
    { type: "renamed", title: "Rain" },
    answered("Third."),
];

/** The list a window holds once it heard `events`, and the one it holds once it read them again. */
const live = (events: AgentEvent[]) => events.reduce(withEvent, [] as AgentEvent[]);
const readAgain = (events: AgentEvent[]) => events.filter((one) => !NEVER_STORED.has(one.type));

/** The items a transcript draws, those folded under a rewind too. */
const drawn = (items: Item[]): Item[] =>
    items.flatMap((item) => (item.kind === "rewound" ? [item, ...drawn(item.dropped)] : [item]));

/** What each row of `events` shows, by its number. */
function rows(events: AgentEvent[]) {
    const numbers = rowNumbers(events);
    return drawn(toItems(events)).map(({ kind, key }) => ({ number: numbers[key], kind }));
}

describe("the number of a row", () => {
    it("is the same in a conversation heard live and read again, folded rows too", () => {
        // At every moment of it: before the rewind, right after it, and on from there.
        for (let heard = 1; heard <= HEARD.length; heard++) {
            const events = live(HEARD.slice(0, heard));
            const stored = readAgain(events);
            const beingWritten = events.at(-1)?.type === "text_delta" ? 1 : 0;
            const shown = rows(events);
            expect(shown.slice(0, shown.length - beingWritten)).toEqual(rows(stored));
        }
        const kinds = rows(live(HEARD)).map(({ kind }) => kind);
        expect(kinds).toEqual([
            "user",
            "text",
            "view",
            "rewound",
            "user",
            "text",
            "view_updated",
            "user",
            "text",
        ]);
    });

    it("is what the item's key is not: the place of its event differs", () => {
        const keys = (events: AgentEvent[]) => drawn(toItems(events)).map(({ key }) => key);
        expect(keys(live(HEARD))).not.toEqual(keys(readAgain(live(HEARD))));
    });

    it("is one row's alone, whatever the list holds", () => {
        const bare = [...NEVER_STORED].filter((type) => type !== "text_delta");
        const between = bare.flatMap((type) => [answered(type), { type } as AgentEvent]);
        const numbers = rowNumbers([...between, said("Go on."), writing("On it")]);
        expect(new Set(numbers).size).toBe(numbers.length);
        // The reply being written is the only row there is of what is never stored.
        expect(toItems(between).map(({ kind }) => kind)).toEqual(bare.map(() => "text"));
    });

    it("stays with a reply as it is written, and as it is finished", () => {
        const start = live([said("Go on."), context, writing("On")]);
        const more = [context, compacting, writing(" it")].reduce(withEvent, start);
        const last = (events: AgentEvent[]) => rows(events).at(-1);
        expect(last(start)).toEqual({ number: 1, kind: "text" });
        expect(last(more)).toEqual(last(start));
        expect(last(withEvent(more, answered("On it.")))).toEqual(last(start));
    });

    it("goes to what is stored before a reply is finished, which then has the next", () => {
        const start = live([said("Go on."), writing("On it")]);
        const renamed = withEvent(start, { type: "renamed", title: "Rain" });
        expect(rowNumbers(renamed)).toEqual([0, 1, 2]);
        expect(rowNumbers(withEvent(renamed, answered("On it.")))).toEqual([0, 1, 2]);
    });
});

describe("a fork and a rewind", () => {
    const { askToRewind } = useStore.getState();
    beforeEach(() => {
        vi.spyOn(api, "sessionFork").mockRejectedValue("not in a test");
    });
    afterEach(() => {
        vi.restoreAllMocks();
        useStore.setState({ events: {}, askToRewind });
    });

    /** Which messages the core is asked for, from each message `events` shows. */
    async function askedFor(events: AgentEvent[]) {
        const asked: unknown[] = [];
        useStore.setState({
            events: { 3: events },
            askToRewind: (ask) => void asked.push(ask),
            report: () => undefined,
        });
        for (const item of drawn(toItems(events))) {
            if (item.kind === "user") {
                await forkFromMessage(3, item.key);
                editFromMessage(3, item.key);
                asked.push([item.text, vi.mocked(api.sessionFork).mock.lastCall?.[1]]);
            }
        }
        return asked;
    }

    it("ask for the same message in a conversation heard live and read again", async () => {
        const events = live(HEARD);
        const asked = await askedFor(events);
        expect(asked).toEqual([
            { sessionId: 3, message: 0 },
            ["one", 0],
            { sessionId: 3, message: 1 },
            ["two", 1],
            { sessionId: 3, message: 2 },
            ["two again", 2],
        ]);
        expect(await askedFor(readAgain(events))).toEqual(asked);
    });
});
