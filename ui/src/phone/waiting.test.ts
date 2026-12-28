import { describe, expect, it } from "vitest";
import type { AgentEvent, Project, Session, Task } from "../api/types";
import { inbox } from "../inbox";
import { PLAN_TOOL } from "../transcript";
import { wordsFor } from "../wording";
import {
    type Asked,
    askCount,
    askedSince,
    type CardShows,
    cardShows,
    type Entry,
    fitted,
    followed,
    type List,
    laidOut,
    nextWaiting,
    readsWhen,
    roomsFor,
    settledSaid,
} from "./waiting";

const NOW = Date.UTC(2026, 10, 28, 12);
const LATER = NOW / 1000 + 3600;

const session = (id: number, status: Session["status"], more: Partial<Session> = {}) =>
    ({
        id,
        status,
        unread: false,
        title: `s${id}`,
        snoozed_until: null,
        parent: null,
        interactive: false,
        waits_on: null,
        status_since: null,
        ...more,
    }) as Session;
const unread = (id: number) => session(id, "idle", { unread: true });
const task = (name: string, sessions: Session[], more: Partial<Task> = {}) =>
    ({ name, sessions, archived: false, done_at: null, ...more }) as Task;
const project = (name: string, tasks: Task[]) => ({ name, tasks }) as Project;

/** One repository with one task that holds `sessions`. */
const holding = (...sessions: Session[]) => [project("storefront", [task("login", sessions)])];

/** Two that ask, one that failed and one with an unread reply, between two others. */
const sample = () =>
    holding(
        session(1, "working"),
        unread(2),
        session(3, "waiting"),
        session(4, "errored"),
        session(5, "waiting"),
        session(6, "idle"),
    );

/** `projects` with session `id` changed as `change` says, or gone for `null`. */
function changed(projects: Project[], id: number, change: Partial<Session> | null): Project[] {
    return projects.map((one) => ({
        ...one,
        tasks: one.tasks.map((held) => ({
            ...held,
            sessions: held.sessions.flatMap((each) => {
                if (each.id !== id) {
                    return [each];
                }
                return change === null ? [] : [{ ...each, ...change }];
            }),
        })),
    }));
}

const ROOMS = roomsFor(16, 700);

/** Where each entry stands on the screen, from the top: whose it is, from where and how high. */
function places(list: List) {
    let from = 0;
    return list.entries.map(({ session: { id }, shape }) => {
        const place = { id, shape, from, high: ROOMS[shape] };
        from += place.high;
        return place;
    });
}

const ids = (list: List) => list.entries.map((entry) => entry.session.id);

const request = (id: string, tool: string, input: unknown = {}): AgentEvent => ({
    type: "permission_request",
    request_id: id,
    tool_name: tool,
    input,
    description: null,
});
const push = request("r1", "Bash", { command: "git push" });
const plan = request("p1", PLAN_TOOL, { plan: "Do it" });
const read = (...events: AgentEvent[]): Asked => ({ state: "read", events });

/** The entry of session `id` listed as `shape`, or as whatever it is listed first. */
function entry(list: List, id: number, shape?: Entry["shape"]): Entry {
    const found = list.entries.find(
        (one) => one.session.id === id && (shape === undefined || one.shape === shape),
    );
    if (found === undefined) {
        throw new Error(`session ${id} is not listed`);
    }
    return found;
}

describe("the list as it is laid out", () => {
    it("is the inbox: what asks, what failed, then the unread replies", () => {
        const list = laidOut(sample(), NOW, 0);
        expect(ids(list)).toEqual([3, 5, 4, 2]);
        expect(ids(list)).toEqual(inbox(sample(), NOW).map((item) => item.session.id));
        expect(list.entries.some((one) => one.joined)).toBe(false);
    });

    it("leaves out what is snoozed", () => {
        const list = laidOut(changed(sample(), 3, { snoozed_until: LATER }), NOW, 0);
        expect(ids(list)).toEqual([5, 4, 2]);
    });
});

describe("the list while it is on the screen", () => {
    const list = laidOut(sample(), NOW, 0);
    const since = (projects: Project[]) => followed(list, projects, NOW);

    it("moves nothing, whatever becomes of a session on it", () => {
        const became: [string, number, Partial<Session> | null][] = [
            ["its request was answered", 3, { status: "working" }],
            ["its turn ended since", 3, { status: "idle", unread: true }],
            ["it failed", 3, { status: "errored" }],
            ["it was closed or removed", 3, null],
            ["it was snoozed", 3, { snoozed_until: LATER }],
            ["it got another title", 3, { title: "A title that takes far more room than that" }],
            [
                "it has more running in the background",
                3,
                { background: { agents: 2, commands: 3 } },
            ],
            ["it went on after it failed", 4, { status: "working" }],
            ["the failed one was closed", 4, null],
            ["its reply was read", 2, { unread: false }],
            ["the one with a reply was closed", 2, null],
        ];
        for (const [what, id, change] of became) {
            const next = since(changed(sample(), id, change));
            expect(places(next), what).toEqual(places(list));
            expect(next.round, what).toBe(list.round);
        }
    });

    it("has another request of the same session on the card it has", () => {
        const answered = since(changed(sample(), 3, { status: "working" }));
        const again = followed(answered, sample(), NOW);
        expect(places(again)).toEqual(places(list));
        expect(entry(again, 3).session.status).toBe("waiting");
        expect(askedSince(again)).toBe(0);
    });

    it("is the very same while nothing on it changed", () => {
        const projects = sample();
        const laid = laidOut(projects, NOW, 0);
        expect(followed(laid, projects, NOW)).toBe(laid);
        expect(followed(laid, [...projects, project("fsum", [])], NOW)).toBe(laid);
    });

    it("takes what waits since at its very end, however urgent it is", () => {
        const one = since(changed(sample(), 6, { unread: true }));
        const two = followed(
            one,
            changed(changed(sample(), 6, { unread: true }), 1, { status: "waiting" }),
            NOW,
        );
        expect(places(two).slice(0, 4)).toEqual(places(list));
        expect(ids(two)).toEqual([3, 5, 4, 2, 6, 1]);
        expect(two.entries.map((each) => each.joined)).toEqual([
            false,
            false,
            false,
            false,
            true,
            true,
        ]);
        // An unread reply is new, but asks for nothing.
        expect(askedSince(one)).toBe(0);
        expect(askedSince(two)).toBe(1);
    });

    it("gives one that asks a card of its own where it has none with room for a request", () => {
        for (const id of [2, 4]) {
            const asks = since(changed(sample(), id, { status: "waiting" }));
            expect(places(asks).slice(0, 4)).toEqual(places(list));
            expect(ids(asks)).toEqual([3, 5, 4, 2, id]);
            expect(entry(asks, id, "waiting").joined).toBe(true);
            // Once, not each time it is looked at.
            const again = changed(sample(), id, { status: "waiting", title: "Another" });
            expect(ids(followed(asks, again, NOW))).toEqual([3, 5, 4, 2, id]);
        }
    });

    it("gives no second entry to one that failed or has a reply", () => {
        expect(ids(since(changed(sample(), 3, { status: "errored" })))).toEqual(ids(list));
        const replied = since(changed(sample(), 3, { status: "idle", unread: true }));
        expect(ids(replied)).toEqual(ids(list));
    });

    it("counts none as new that was answered or went since", () => {
        const asks = changed(sample(), 1, { status: "waiting" });
        const joined = since(asks);
        expect(askedSince(joined)).toBe(1);
        expect(askedSince(followed(joined, sample(), NOW))).toBe(0);
        expect(askedSince(followed(joined, changed(asks, 1, null), NOW))).toBe(0);
    });

    it("lets go of a request that went to an architect as it was listed", () => {
        const asks = { status: "waiting", status_since: 50 } as const;
        const joined = since(changed(sample(), 1, asks));
        expect(ids(joined)).toEqual([...ids(list), 1]);
        const put = changed(sample(), 1, { ...asks, waits_on: 9 });
        expect(ids(followed(joined, put, NOW))).toEqual(ids(list));
        // It is listed once it comes back to the user.
        expect(ids(followed(followed(joined, put, NOW), changed(put, 1, asks), NOW))).toEqual(
            ids(list),
        );
        const back = changed(put, 1, { waits_on: null });
        expect(ids(followed(followed(joined, put, NOW), back, NOW))).toEqual([...ids(list), 1]);
        // With another under it, or listed for an earlier request, it stays where it is.
        const under = followed(joined, changed(changed(sample(), 1, asks), 6, asks), NOW);
        const stays = followed(under, changed(put, 6, asks), NOW);
        expect(ids(stays)).toEqual([...ids(list), 1, 6]);
        expect(cardShows(entry(stays, 1), read(push))).toEqual({ kind: "answered" });
        expect(readsWhen(entry(stays, 1))).toBeNull();
        const later = changed(sample(), 1, { ...asks, status_since: 60, waits_on: 9 });
        expect(ids(followed(joined, later, NOW))).toEqual([...ids(list), 1]);
    });

    it("knows a session that is gone by what it was last called", () => {
        const renamed = since(changed(sample(), 3, { title: "Fix the login" }));
        const gone = entry(followed(renamed, changed(sample(), 3, null), NOW), 3);
        expect(gone).toMatchObject({ there: "gone", project: "storefront", task: "login" });
        expect(gone.session.title).toBe("Fix the login");
    });

    it("takes the sessions of a removed task for gone", () => {
        const removed = [project("storefront", [task("login", [], { archived: true })])];
        expect(since(removed).entries.map((each) => each.there)).toEqual(Array(4).fill("gone"));
    });

    it("wakes a snoozed one where it stands", () => {
        const asleep = changed(sample(), 3, { snoozed_until: LATER });
        const snoozed = since(asleep);
        expect(entry(snoozed, 3).there).toBe("snoozed");
        const woken = followed(snoozed, asleep, (LATER + 1) * 1000);
        expect(entry(woken, 3).there).toBe("here");
        expect(places(woken)).toEqual(places(list));
    });

    it("is laid out by itself while nothing is on it, and stays empty while nothing waits", () => {
        const empty = laidOut(holding(session(1, "working")), NOW, 3);
        expect(followed(empty, holding(session(1, "idle")), NOW)).toBe(empty);
        const first = followed(empty, sample(), NOW);
        expect(first).toEqual(laidOut(sample(), NOW, 4));
    });

    it("is in order again once it is laid out anew, without what was answered", () => {
        const now = changed(changed(sample(), 1, { status: "waiting" }), 3, { status: "working" });
        expect(ids(since(now))).toEqual([3, 5, 4, 2, 1]);
        const anew = laidOut(now, NOW, 1);
        expect(ids(anew)).toEqual([1, 5, 4, 2]);
        expect(ids(anew)).toEqual(inbox(now, NOW).map((item) => item.session.id));
    });
});

describe("the room of each entry", () => {
    it("is some 280 pixels for a request at the usual text size, less for a failure", () => {
        expect(roomsFor(16, 700).waiting).toBe(280);
        expect(roomsFor(16, 700).errored).toBeLessThan(200);
    });

    it("grows with the text, and is never higher than what shows of the list", () => {
        expect(roomsFor(24, 700).waiting).toBe(420);
        expect(roomsFor(32, 480).waiting).toBe(480);
        expect(roomsFor(16, 165)).toMatchObject({ waiting: 165, errored: 152 });
    });

    it("leaves a row high enough to press", () => {
        expect(roomsFor(10, 700).unread).toBe(56);
        expect(roomsFor(32, 40).unread).toBe(56);
        expect(roomsFor(32, 700).unread).toBeGreaterThan(100);
    });

    it("is worked out again as the text gets another size, by a small step too", () => {
        // The user's own size comes after the list where the host says it only then.
        const normal = fitted(null, { width: 412, text: 16, shown: 800 });
        expect(normal.rooms).toEqual(roomsFor(16, 800));
        const larger = fitted(normal, { width: 412, text: 24, shown: 798 });
        expect(larger.rooms).toEqual(roomsFor(24, 798));
        expect(larger.rooms.waiting).toBe(420);
        const step = fitted(normal, { width: 412, text: 17.6, shown: 800 });
        expect(step.rooms.waiting).toBe(308);
    });

    it("is worked out again as the list gets wider, and stays as it only gets lower", () => {
        const upright = fitted(null, { width: 412, text: 24, shown: 800 });
        expect(fitted(upright, { width: 412, text: 24, shown: 300 })).toBe(upright);
        const turned = fitted(upright, { width: 915, text: 24, shown: 300 });
        expect(turned.rooms.waiting).toBe(300);
    });
});

describe("what a card shows", () => {
    const list = laidOut(sample(), NOW, 0);
    const asking = entry(list, 3);
    const failed = entry(list, 4);
    const now = (one: Entry, change: Partial<Session>): Entry => ({
        ...one,
        session: { ...one.session, ...change },
    });
    const kinds = (asked: Asked) => cardShows(asking, asked).kind;
    const answerable = (shows: CardShows) =>
        shows.kind === "requests" ? shows.requests.map((item) => item.requestId) : [];

    it("is what can be answered there: a permission, questions and a new site", () => {
        const question = request("q1", "AskUserQuestion", {
            questions: [{ question: "Which?", header: "", options: [{ label: "A" }] }],
        });
        const site: AgentEvent = {
            type: "site_asked",
            request_id: "s1",
            host: "docs.example.com",
            url: "https://docs.example.com/guide",
            tab: "T1",
            local: false,
        };
        const shows = cardShows(asking, read(push, question, site));
        expect(answerable(shows)).toEqual(["r1", "q1", "s1"]);
    });

    it("never offers a plan for approval, alone or beside something else", () => {
        expect(cardShows(asking, read(plan))).toEqual({ kind: "plan", also: [] });
        const beside = cardShows(asking, read(plan, push));
        expect(answerable(beside)).toEqual(["r1"]);
        expect(beside).toMatchObject({ also: ["a plan"] });
    });

    it("leaves a proposed change and a command's choices to the conversation", () => {
        const proposed: AgentEvent = {
            type: "config_proposed",
            request_id: "c1",
            title: "Add a rule",
            detail: "",
        };
        const choices: AgentEvent = {
            type: "command_asked",
            request_id: "m1",
            command: "model",
            questions: [
                {
                    question: "Which?",
                    header: "",
                    multiSelect: false,
                    options: [{ label: "A", description: "" }],
                },
            ],
        };
        const also = ["a proposed change", "the choices of /model"];
        const beside = cardShows(asking, read(proposed, choices, push));
        expect(answerable(beside)).toEqual(["r1"]);
        expect(beside).toMatchObject({ also });
        expect(cardShows(asking, read(plan, proposed, choices))).toEqual({ kind: "plan", also });
        expect(cardShows(asking, read(proposed))).toEqual({
            kind: "conversation",
            also: ["a proposed change"],
        });
        expect(kinds(read())).toBe("conversation");
    });

    it("is nothing yet while it is read, and says so where that failed", () => {
        expect(kinds({ state: "reading" })).toBe("reading");
        expect(kinds({ state: "failed" })).toBe("unreadable");
        expect(cardShows(failed, { state: "reading" }).kind).toBe("reading");
        expect(cardShows(failed, { state: "failed" }).kind).toBe("unreadable");
    });

    it("says that a helper waits in its terminal", () => {
        const helper = now(asking, { interactive: true });
        expect(cardShows(helper, { state: "reading" })).toEqual({ kind: "terminal" });
    });

    it("says how a session stopped, whichever card it has", () => {
        const exited: AgentEvent = { type: "exited", code: 1, stderr: "boom" };
        const said = "The agent stopped with exit code 1.\nboom";
        expect(cardShows(failed, read(exited))).toEqual({ kind: "stopped", said });
        const failedSince = now(asking, { status: "errored" });
        expect(cardShows(failedSince, read(push, exited))).toEqual({ kind: "stopped", said });
        expect(cardShows(failed, read())).toEqual({ kind: "stopped", said: null });
    });

    it("asks for nothing once it was answered, whatever was last read of it", () => {
        for (const status of ["working", "idle"] as const) {
            expect(cardShows(now(asking, { status }), read(push))).toEqual({ kind: "answered" });
            expect(cardShows(now(failed, { status }), read())).toEqual({ kind: "went-on" });
        }
        expect(cardShows(now(failed, { status: "waiting" }), read(push))).toEqual({
            kind: "asks-below",
        });
        expect(cardShows({ ...asking, there: "gone" }, read(push))).toEqual({ kind: "gone" });
        expect(cardShows({ ...asking, there: "snoozed" }, read(push))).toEqual({ kind: "snoozed" });
    });

    it("is said in words once there is nothing to do on it", () => {
        const words = wordsFor("plain");
        const said = (kind: "answered" | "snoozed" | "gone") =>
            settledSaid({ kind }, words, "09:00");
        expect(said("answered")).toBe("It no longer waits for you.");
        expect(said("snoozed")).toBe("Snoozed until 09:00.");
        expect(said("gone")).toBe("This session is no longer open.");
        expect(settledSaid({ kind: "plan", also: [] }, words, "")).toBeNull();
    });

    it("needs the conversation of what asks first, then of what failed, and no other", () => {
        expect(readsWhen(asking)).toBe("first");
        expect(readsWhen(failed)).toBe("later");
        expect(readsWhen(entry(list, 2))).toBeNull();
        expect(readsWhen(now(asking, { interactive: true }))).toBeNull();
        expect(readsWhen(now(asking, { status: "working" }))).toBeNull();
        expect(readsWhen(now(failed, { status: "waiting" }))).toBeNull();
        expect(readsWhen({ ...asking, there: "snoozed" })).toBeNull();
    });
});

describe("the number on the tab", () => {
    it("counts what asks, and nothing that failed, is unread or is snoozed", () => {
        expect(askCount(sample(), NOW)).toBe(2);
        expect(askCount(changed(sample(), 3, { snoozed_until: LATER }), NOW)).toBe(1);
        expect(askCount(holding(session(1, "errored"), unread(2)), NOW)).toBe(0);
    });
});

describe("the next session that waits", () => {
    const projects = [
        project("storefront", [
            task("done", [session(9, "waiting")], { done_at: 1 }),
            task("login", [
                session(1, "waiting"),
                session(2, "working"),
                session(3, "waiting"),
                // Works for 1, and so is listed under it.
                session(4, "waiting", { parent: 1 }),
            ]),
        ]),
        project("fsum", [task("sums", [session(5, "waiting"), session(6, "errored")])]),
    ];
    const next = (from: number, of = projects) => nextWaiting(of, NOW, from)?.session.id;

    it("is the one after this in the sidebar's order, and round to the first", () => {
        const round = [1];
        for (let from = next(1); from !== undefined && from !== 1; from = next(from)) {
            round.push(from);
        }
        expect(round).toEqual([1, 4, 3, 9, 5]);
        expect(next(5)).toBe(1);
    });

    it("is found from one that waits for nothing, and says how many wait beside it", () => {
        expect(nextWaiting(projects, NOW, 2)).toMatchObject({ session: { id: 3 }, waiting: 5 });
        expect(nextWaiting(projects, NOW, 3)?.waiting).toBe(4);
    });

    it("is none while no other waits, a failed, an unread and a snoozed one aside", () => {
        const others = [session(6, "errored"), unread(7)];
        const asleep = session(8, "waiting", { snoozed_until: LATER });
        expect(nextWaiting(holding(session(1, "waiting"), ...others, asleep), NOW, 1)).toBeNull();
        expect(nextWaiting([], NOW, 1)).toBeNull();
    });
});
