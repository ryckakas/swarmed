import { describe, expect, it } from "vitest";
import type { Api } from "../api/client";
import { createMockApi } from "../api/mock";
import type { AgentEvent, Project, Session, Task } from "../api/types";
import { useStore } from "../store";
import { askedNow, inTurn } from "./useAsked";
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

describe("askedNow", () => {
    const old: AgentEvent[] = [{ type: "text", text: "old" }];
    const now: AgentEvent[] = [{ type: "text", text: "now" }];

    it("goes by the last it had after a new link, until it is read again", () => {
        expect(askedNow(undefined, false, undefined)).toEqual({ state: "reading" });
        expect(askedNow(old, false, undefined)).toEqual({ state: "read", events: old });
        expect(askedNow(undefined, false, old)).toEqual({ state: "read", events: old });
        expect(askedNow(now, false, old)).toEqual({ state: "read", events: now });
    });

    it("says that a read failed, even where it had something before", () => {
        expect(askedNow(undefined, true, undefined)).toEqual({ state: "failed" });
        expect(askedNow(undefined, true, old)).toEqual({ state: "failed" });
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
        const session = { id: 7, status: "waiting", title: "s7", snoozed_until: null } as Session;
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
            const asked = askedNow(state.asked[7]?.events, false, undefined);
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
