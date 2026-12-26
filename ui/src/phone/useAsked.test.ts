import { describe, expect, it } from "vitest";
import type { Api } from "../api/client";
import { createMockApi } from "../api/mock";
import type { AgentEvent, Project, Session, Task } from "../api/types";
import { useStore } from "../store";
import { askedNow, inTurn, type Kept, keptAfter, NOTHING_KEPT } from "./useAsked";
import { cardShows, followed, laidOut } from "./waiting";

/** A read that ends when `end` is called, and notes in `started` that it was begun. */
function read(started: string[], name: string) {
    let end: (error?: Error) => void = () => undefined;
    const ended = new Promise<void>((resolve, reject) => {
        end = (error) => (error ? reject(error) : resolve());
    });
    const begin = () => {
        started.push(name);
        return ended;
    };
    return { begin, end: (error?: Error) => end(error) };
}

const settled = () => new Promise((resolve) => setTimeout(resolve));

describe("inTurn", () => {
    it("reads what sessions ask at once, and anything else after it", async () => {
        const started: string[] = [];
        const [one, two, other] = ["one", "two", "other"].map((name) => read(started, name));
        const reads = [
            inTurn(one?.begin ?? fails, true),
            // The rows are drawn together, whichever stands first.
            inTurn(other?.begin ?? fails, false),
            inTurn(two?.begin ?? fails, true),
        ];
        await settled();
        expect(started).toEqual(["one", "two"]);
        one?.end();
        two?.end();
        await settled();
        expect(started).toEqual(["one", "two", "other"]);
        other?.end();
        await Promise.all(reads);
    });

    it("goes on after one that failed, which only its own asker hears of", async () => {
        const started: string[] = [];
        const [one, other] = ["one", "other"].map((name) => read(started, name));
        const first = inTurn(one?.begin ?? fails, true);
        const later = inTurn(other?.begin ?? fails, false);
        one?.end(new Error("no link"));
        await expect(first).rejects.toThrow("no link");
        other?.end();
        await expect(later).resolves.toBeUndefined();
        expect(started).toEqual(["one", "other"]);
    });
});

describe("what a card keeps of what it read", () => {
    const one: AgentEvent[] = [{ type: "text", text: "one" }];
    const two: AgentEvent[] = [{ type: "text", text: "two" }];
    type Moment = ["first" | "later" | null, AgentEvent[] | undefined];

    /** What a card shows at each of `moments`, one after the other, from what it kept so far. */
    function course(from: Kept, ...moments: Moment[]) {
        let kept = from;
        return moments.map(([when, stored]) => {
            kept = keptAfter(kept, when, stored);
            const asked = askedNow(stored, kept, true);
            return asked.state === "read" ? asked.events : asked.state;
        });
    }

    it("is the last it had while the session still asks, as after a new link", () => {
        const shown = course(
            NOTHING_KEPT,
            ["first", undefined],
            ["first", one],
            ["first", undefined],
            ["first", two],
        );
        expect(shown).toEqual(["reading", one, one, two]);
    });

    it("is nothing of a request that was answered, once the session asks again", () => {
        const shown = course(
            NOTHING_KEPT,
            ["first", one],
            [null, undefined],
            ["first", undefined],
            ["first", two],
        );
        expect(shown).toEqual([one, "reading", "reading", two]);
    });

    it("has a read that failed told, even where it had something before", () => {
        expect(course({ last: one, failed: true }, ["first", undefined])).toEqual(["failed"]);
        expect(course({ last: undefined, failed: true }, ["later", undefined])).toEqual(["failed"]);
    });

    it("is the last it had while the link is down, whatever could not be read", () => {
        const failed = { last: one, failed: true };
        expect(askedNow(undefined, failed, false)).toEqual({ state: "read", events: one });
        expect(askedNow(undefined, { last: undefined, failed: true }, false)).toEqual({
            state: "failed",
        });
    });

    it("has a read that failed keep nothing from being read that is asked later", () => {
        const failed = { last: one, failed: true };
        expect(course(failed, [null, undefined], ["first", undefined])).toEqual([
            "reading",
            "reading",
        ]);
        // Read since by another way, as by opening the conversation, then forgotten.
        expect(course(failed, ["first", two], ["first", undefined])).toEqual([two, two]);
    });

    it("stays the very same while nothing changes, as it is settled each time it is drawn", () => {
        const kept = keptAfter(NOTHING_KEPT, "first", one);
        expect(keptAfter(kept, "first", one)).toBe(kept);
        expect(keptAfter(kept, "first", undefined)).toBe(kept);
        const none = keptAfter(kept, null, undefined);
        expect(keptAfter(none, null, undefined)).toBe(none);
    });
});

describe("a card as its session goes on", () => {
    const permission = (id: string, tool_name: string, input: unknown): AgentEvent => ({
        type: "permission_request",
        request_id: id,
        tool_name,
        input,
        description: null,
    });
    const site = (request_id: string): AgentEvent => ({
        type: "site_asked",
        request_id,
        host: "docs.example.com",
        url: "https://docs.example.com/guide",
        tab: "T1",
        local: false,
    });
    const questions = [{ question: "Which?", header: "", options: [{ label: "A" }] }];
    const allowed = (request_id: string): AgentEvent => ({
        type: "permission_answered",
        request_id,
        allowed: true,
    });
    const kinds: [string, (id: string) => AgentEvent, (id: string) => AgentEvent][] = [
        ["a permission", (id) => permission(id, "Bash", { command: "git push" }), allowed],
        ["a question", (id) => permission(id, "AskUserQuestion", { questions }), allowed],
        ["a site", site, (id) => ({ type: "site_answered", request_id: id, answer: "once" })],
    ];

    // An answer whose status came a step later would leave a card that waits for nothing it has,
    // with a button into the conversation where Allow was just pressed.
    it.each(kinds)("goes from %s to its answer and to the next in one step each", async (...of) => {
        const [, asks, answers] = of;
        const known = { snoozed_until: null, waits_on: null };
        const session = { id: 7, status: "waiting", title: "s7", ...known } as Session;
        const task = { name: "login", sessions: [session], archived: false, done_at: null };
        const projects = [{ name: "storefront", tasks: [task as unknown as Task] } as Project];
        useStore.setState({ projects, events: {}, asked: {} });
        const api: Api = {
            ...createMockApi(),
            sessionEvents: async () => ({ events: [asks("one")], upto: 1 }),
        };
        await useStore.getState().followAsked(api, 7);

        const list = laidOut(projects, Date.now(), 0);
        const shown = () => {
            const state = useStore.getState();
            const card = followed(list, state.projects, Date.now()).entries[0];
            const asked = askedNow(state.asked[7]?.events, NOTHING_KEPT, true);
            return card && cardShows(card, asked).kind;
        };
        const seen = [shown()];
        const stop = useStore.subscribe(() => seen.push(shown()));
        const { apply } = useStore.getState();
        apply({ session_id: 7, event_id: 2, status: "working", event: answers("one") });
        apply({ session_id: 7, event_id: 3, status: "waiting", event: asks("two") });
        stop();
        expect(seen).toEqual(["requests", "answered", "requests"]);
    });
});

function fails(): never {
    throw new Error("not made");
}
