import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppDraft } from "./api/client";
import type { Project, QueuedMessage } from "./api/types";
import { ASKED_WITHIN } from "./keptDrafts";
import type { NewSetup } from "./phone/startNew";
import type { NewPlace } from "./phoneNew";
import { NO_DRAFT } from "./sending";
import type { Asked, Served } from "./testApp";
import { type Host, type Page, pageWith } from "./testPages";

// Android ends the app at each step of a send, a start, a review and a message that is taken back.
// The next page has what the app was told until then, and nothing else: what does the user see, and
// what is the host asked to do? Nothing may be lost, and nothing may go out a second time.

const session = (id: number, task_id: number) => ({ id, task_id, title: "", status: "idle" });
/** A repository with sessions 4 and 5 in tasks 9 and 10. */
const PROJECTS = [
    {
        name: "shop",
        tasks: [
            { id: 9, name: "one", sessions: [session(4, 9)] },
            { id: 10, name: "two", sessions: [session(5, 10)] },
        ],
    },
] as unknown as Project[];
/** The same once the host has made `task` in it. */
const withTask = (task: object) =>
    PROJECTS.map((project) => ({ ...project, tasks: [...project.tasks, task] })) as Project[];

const PRESSES = ["session_send", "task_start", "session_new", "session_queue_edit"];
const page = (kept: AppDraft[] = [], host: Host = {}) => pageWith(kept, PROJECTS, host);
const asks = ({ app }: Page, name: string) => app.askedFor(`/api/call/${name}`);
const questions = ({ app }: Page) => app.askedFor("/api/press");
/** Lets everything go on that needs no more than a moment, and what is tried again soon. */
const goOn = (ms = 50) => vi.advanceTimersByTimeAsync(ms);
const came = (body: object): Served => ({ body });
const DONE = came({ press: "done", status: 200, answer: null });
const NOT_DONE = came({ press: "not_done" });
const refusedWith = (error: string) => came({ press: "done", status: 500, answer: { error } });

beforeEach(() => {
    vi.useFakeTimers();
});
afterEach(() => {
    vi.useRealTimers();
});

/** Notes what the app has at the moment a press goes out, which it writes before it lets that go. */
function notingAt(one: { page?: Page }, name: string, answer?: Served): [Host, AppDraft[][]] {
    const seen: AppDraft[][] = [];
    const host: Host = {
        [name]: () => {
            seen.push(one.page?.kept() ?? []);
            return answer;
        },
    };
    return [host, seen];
}

/** What was asked as a press, by name: nothing but a question goes out by itself. */
const pressed = (one: Page) => PRESSES.filter((name) => asks(one, name).length > 0);

describe("a message, with the app ended", () => {
    const AT = "1/message/4";
    const box = ({ useStore }: Page) => useStore.getState().drafts[4]?.text;
    const says = ({ useLostMessages, knownOf }: Page) => knownOf(useLostMessages.getState()[4]);
    const sends = (one: Page, text = "Water the roses", more = {}) =>
        one.handOver(
            4,
            { ...NO_DRAFT, text, ...more },
            {
                touch: true,
                commands: [],
                repository: undefined,
            },
        );

    /** A page that sent it from its box, and was not answered, with what the app had as it went out. */
    async function unanswered(text?: string) {
        const at: { page?: Page } = {};
        const [host, seen] = notingAt(at, "session_send");
        const one = await page([], { ...host });
        at.page = one;
        one.useStore.getState().editDraft(4, { text: text ?? "Water the roses" });
        await one.listed();
        void sends(one, text);
        await goOn();
        expect(asks(one, "session_send")).toHaveLength(1);
        return { one, seen };
    }

    it("before it went out, is in the box unsent, and nobody is asked after it", async () => {
        // Its picture is kept on the host first, which has no answer yet.
        const one = await page([], { session_images_keep: undefined });
        const images = [{ key: "k", name: "a.png", data: "AA==", type: "image/png" }];
        one.useStore.getState().editDraft(4, { text: "Water the roses", images: images as never });
        void sends(one, "Water the roses", { images }).catch(() => undefined);
        expect(box(one)).toBeUndefined();
        await goOn(400);
        expect(pressed(one)).toEqual([]);
        expect(one.keptAt(AT)).toEqual({ text: "Water the roses", photos: 1 });
        const next = await page(one.end());
        await next.listed();
        await goOn(5000);
        expect(box(next)).toBe("Water the roses");
        expect(says(next)).toBeNull();
        expect([questions(next), pressed(next)]).toEqual([[], []]);
    });

    it("is marked with its press before that goes out, and never as one that did not", async () => {
        const { one, seen } = await unanswered();
        const [press] = asks(one, "session_send");
        const mark = {
            command: "session_send",
            key: press?.headers["swarmed-press"],
            run: press?.headers["swarmed-run"],
            at: expect.any(Number),
        };
        expect(seen).toHaveLength(1);
        expect(JSON.parse(seen[0]?.[0]?.text ?? "")).toMatchObject({
            text: "",
            sent: [{ text: "Water the roses", press: mark, shown: true }],
        });
        // At no moment was there none of it, from the first letter on.
        const texts = one.app.toldOf("draft").map(({ text }) => text ?? "");
        expect(texts.every((text) => text.includes("Water the roses"))).toBe(true);
    });

    it("is gone once it was answered, and with it all that the app had", async () => {
        const { one } = await unanswered();
        const id = asks(one, "session_send")[0]?.id ?? 0;
        one.app.answers(id);
        one.app.sends(id, ["null"], true);
        await goOn();
        expect(one.kept()).toEqual([]);
        const next = await page(one.end());
        expect(box(next)).toBeUndefined();
    });

    it("before the answer, is asked after by its name, and leaves the box as it was sent", async () => {
        const { one } = await unanswered();
        const key = asks(one, "session_send")[0]?.headers["swarmed-press"];
        const host: Host = { press: undefined };
        const next = await page(one.end(), host);
        // Before the host said anything it is there, and may not be sent.
        expect([box(next), says(next)]).toEqual(["Water the roses", "sought"]);
        await goOn();
        expect(questions(next)).toEqual([]);
        await next.listed();
        await goOn();
        const [question] = questions(next);
        expect(question?.headers["swarmed-press"]).toBe(key);
        next.app.answers(question?.id ?? 0);
        next.app.sends(question?.id ?? 0, [JSON.stringify((DONE as { body: unknown }).body)], true);
        await goOn();
        expect([box(next), says(next)]).toEqual([undefined, null]);
        expect(next.kept()).toEqual([]);
        expect(pressed(next)).toEqual([]);
    });

    it("that the host did not get, stays, is said not to be sent, and may be sent again", async () => {
        const { one } = await unanswered();
        const next = await page(one.end(), { press: NOT_DONE });
        await next.listed();
        await goOn();
        expect([box(next), says(next)]).toEqual(["Water the roses", "not_done"]);
        // It is a text like any other from here on.
        expect(next.keptAt(AT)).toEqual({ text: "Water the roses" });
        const third = await page(next.end());
        expect([box(third), says(third)]).toEqual(["Water the roses", null]);
    });

    it("that the host refused, stays, with the host's words", async () => {
        const { one } = await unanswered();
        const next = await page(one.end(), { press: refusedWith("The agent is not installed.") });
        await next.listed();
        await goOn();
        expect([box(next), says(next)]).toEqual(["Water the roses", null]);
        expect(next.useStore.getState().problem).toContain("The agent is not installed.");
        expect(next.keptAt(AT)).toEqual({ text: "Water the roses" });
    });

    it.each<[string, Served]>([
        ["runs anew since", came({ press: "another_run" })],
        ["no longer knows what came of it", came({ press: "answer_gone" })],
    ])("goes by the conversation and the queue where the host %s", async (_, press) => {
        const sentAs = { type: "user_message", text: "Water the roses" };
        for (const [conversation, left] of [
            [[sentAs], undefined],
            [[], "Water the roses"],
        ] as const) {
            const { one } = await unanswered();
            // As the page before had not read them, one that is there may be from before.
            const kept = one.end().map(({ place, text }) => ({
                place,
                text: text.replace('"shown"', '"before":0,"shown"'),
            }));
            const next = await page(kept, {
                press,
                session_events: { body: { events: conversation, upto: 0 } },
            });
            await next.listed();
            next.useStore.setState({ selectedSessionId: 4 });
            await next.useStore.getState().open(next.api, 4);
            await goOn(5000);
            expect(box(next)).toBe(left);
            expect(says(next)).toBe(left === undefined ? null : "missing");
            expect(pressed(next)).toEqual([]);
        }
    });

    it.each([
        ["of more than 20 hours ago", ASKED_WITHIN + 1],
        ["of a time to come, by a clock that was set back", -60_000],
    ])("%s is never asked after, as the host may have forgotten it", async (_, age) => {
        const { one } = await unanswered();
        const kept = one.end();
        vi.setSystemTime(Date.now() + age);
        const next = await page(kept, { press: NOT_DONE });
        await next.listed();
        await goOn(5000);
        expect(questions(next)).toEqual([]);
        expect(box(next)).toBe("Water the roses");
        expect(says(next)).toBe("asked");
        // It stays marked: the page after this one does not take it for unsent either.
        expect(next.keptAt(AT)).toMatchObject({ sent: [{ inBox: true }] });
        const third = await page(next.end(), { press: NOT_DONE });
        expect(says(third)).toBe("sought");
    });

    it("waits for the link, however long, and asks as soon as there is one", async () => {
        const { one } = await unanswered();
        const host: Host = { press: DONE };
        const next = await page(one.end(), host);
        const down = { up: false, kind: "offline", since: 1, trying: false } as const;
        next.useStore.setState({ link: down });
        await next.listed();
        next.useStore.setState({ link: down });
        await goOn(60 * 60_000);
        expect(questions(next)).toEqual([]);
        expect([box(next), says(next)]).toEqual(["Water the roses", "sought"]);
        next.useStore.setState({ link: { up: true } });
        await goOn();
        expect(questions(next)).toHaveLength(1);
        expect([box(next), says(next)]).toEqual([undefined, null]);
        expect(next.kept()).toEqual([]);
        expect(pressed(next)).toEqual([]);
    });

    it("is out of the box alone, where more was typed there since", async () => {
        const { one } = await unanswered();
        one.useStore.getState().editDraft(4, { text: "And the hedge" });
        one.turns("hidden");
        const next = await page(one.end(), { press: DONE });
        expect(box(next)).toBe("Water the roses\n\nAnd the hedge");
        await next.listed();
        await goOn();
        expect(box(next)).toBe("And the hedge");
        expect(next.keptAt(AT)).toEqual({ text: "And the hedge" });
    });

    it("is asked after once more by the page after that, with the same words in the box", async () => {
        const { one } = await unanswered();
        const next = await page(one.end(), { press: undefined });
        await next.listed();
        await goOn();
        const third = await page(next.end(), { press: DONE });
        expect([box(third), says(third)]).toEqual(["Water the roses", "sought"]);
        await third.listed();
        await goOn();
        expect([box(third), says(third)]).toEqual([undefined, null]);
        expect(third.kept()).toEqual([]);
    });

    it("of two on their way, has each of them back in its order, and each by itself", async () => {
        const { one } = await unanswered("First");
        void sends(one, "Second");
        await goOn();
        const [first, second] = asks(one, "session_send").map(
            ({ headers }) => headers["swarmed-press"],
        );
        const press = ({ headers }: Asked) =>
            headers["swarmed-press"] === first ? DONE : NOT_DONE;
        const next = await page(one.end(), { press });
        expect(box(next)).toBe("First\n\nSecond");
        await next.listed();
        await goOn();
        expect(
            questions(next)
                .map(({ headers }) => headers["swarmed-press"])
                .sort(),
        ).toEqual([first, second].sort());
        expect(box(next)).toBe("Second");
    });
});

describe("a start from New, with the app ended", () => {
    const HOW: NewSetup = {
        branch: null,
        environment: undefined as never,
        account: undefined as never,
        setup: { agent: null, model: "", supervision: "auto" } as never,
    };
    const NAMED = { body: { name: "plant-hedge", title: "Plant a hedge" } };
    const HOME: NewPlace = { home: "shop" };
    const words = ({ useStore }: Page) => useStore.getState().newTaskDrafts.shop?.text;
    const known = ({ useStore }: Page, key = "shop") => useStore.getState().newStarted[key]?.known;

    /** Presses Start in the page made last, whose modules are the ones that are loaded by now. */
    async function pressStart(place: NewPlace) {
        (await import("./phone/startNew")).pressStart(place, HOW);
    }

    async function started(host: Host, place = HOME) {
        const one = await page([], { task_name_for: NAMED, ...host });
        await one.listed();
        one.useStore.getState().editNewWords(place, { text: "Plant a hedge" });
        await pressStart(place);
        await goOn();
        return one;
    }

    it("before it was asked for, has its words, and Start is free", async () => {
        const one = await started({ task_name_for: undefined });
        one.turns("hidden");
        expect(pressed(one)).toEqual([]);
        const next = await page(one.end());
        await next.listed();
        await goOn();
        expect([words(next), known(next)]).toEqual(["Plant a hedge", undefined]);
        expect([questions(next), pressed(next)]).toEqual([[], []]);
    });

    it("is marked before it goes out, with its name and what was there before it", async () => {
        const at: { page?: Page } = {};
        const [host, seen] = notingAt(at, "task_start");
        const one = await page([], { task_name_for: NAMED, ...host });
        at.page = one;
        await one.listed();
        one.useStore.getState().editNewWords(HOME, { text: "Plant a hedge" });
        await pressStart(HOME);
        await goOn();
        const key = asks(one, "task_start")[0]?.headers["swarmed-press"];
        expect(JSON.parse(seen[0]?.[0]?.text ?? "")).toMatchObject({
            text: "Plant a hedge",
            start: {
                press: { command: "task_start", key },
                name: "plant-hedge",
                before: [9, 10],
            },
        });
    });

    it("before the answer, holds Start, and is started once the host says so", async () => {
        const one = await started({ task_start: undefined });
        const host: Host = { press: undefined };
        const next = await page(one.end(), host);
        expect([words(next), known(next)]).toEqual(["Plant a hedge", "sought"]);
        // A press on Start does nothing meanwhile.
        await pressStart(HOME);
        await next.listed();
        await goOn();
        expect(pressed(next)).toEqual([]);
        const made = { id: 20, name: "plant-hedge", sessions: [session(21, 20)] };
        host.overview = { body: withTask(made) };
        const [question] = questions(next);
        const body = { press: "done", status: 200, answer: { session: session(21, 20) } };
        next.app.answers(question?.id ?? 0);
        next.app.sends(question?.id ?? 0, [JSON.stringify(body)], true);
        await goOn();
        expect([words(next), known(next)]).toEqual([undefined, "there"]);
        expect(next.useStore.getState().newStarted.shop).toMatchObject({ session: 21 });
        expect(next.kept()).toEqual([]);
        expect(pressed(next)).toEqual([]);
    });

    it("that the host did not get, may be started again, and is no more marked", async () => {
        const one = await started({ task_start: undefined });
        const next = await page(one.end(), { press: NOT_DONE });
        await next.listed();
        await goOn(500);
        expect([words(next), known(next)]).toEqual(["Plant a hedge", "not_done"]);
        expect(next.keptAt("1/new-task/shop")).toEqual({ text: "Plant a hedge" });
    });

    it("that the host refused, has its words and says why", async () => {
        const one = await started({ task_start: undefined });
        const next = await page(one.end(), { press: refusedWith("No room for a worktree.") });
        await next.listed();
        await goOn(500);
        expect([words(next), known(next)]).toEqual(["Plant a hedge", undefined]);
        expect(next.useStore.getState().problem).toContain("No room for a worktree.");
        expect(next.keptAt("1/new-task/shop")).toEqual({ text: "Plant a hedge" });
    });

    it.each([
        ["is found in the tree", true],
        ["may be started again where the tree has none", false],
    ])("of more than 20 hours ago is not asked after, and %s", async (_, isThere) => {
        const one = await started({ task_start: undefined });
        const kept = one.end();
        vi.setSystemTime(Date.now() + ASKED_WITHIN + 1);
        const made = { id: 20, name: "plant-hedge", sessions: [session(21, 20)] };
        const overview = { body: isThere ? withTask(made) : PROJECTS };
        const next = await page(kept, { press: NOT_DONE, overview });
        await next.listed();
        await goOn(5000);
        expect(questions(next)).toEqual([]);
        expect([words(next), known(next)]).toEqual(
            isThere ? [undefined, "there"] : ["Plant a hedge", "missing"],
        );
    });

    it("of a session in a task, has the words in its message box, to be sent from there", async () => {
        const place = { home: "shop", task: 10 };
        const one = await started({ session_new: undefined }, place);
        const answer = session(22, 10);
        const tasks = PROJECTS[0]?.tasks.map((task) =>
            task.id === 10 ? { ...task, sessions: [...task.sessions, answer] } : task,
        );
        const overview = { body: [{ ...PROJECTS[0], tasks }] };
        const next = await page(one.end(), {
            press: came({ press: "done", status: 200, answer }),
            overview,
        });
        expect(known(next, "#10")).toBe("sought");
        await next.listed();
        await goOn(500);
        expect(known(next, "#10")).toBe("there");
        expect(next.useStore.getState().drafts[22]?.text).toBe("Plant a hedge");
        expect(next.useStore.getState().newSessionDrafts).toEqual({});
        expect(next.kept().map(({ place: at }) => at)).toEqual(["1/message/22"]);
        expect(pressed(next)).toEqual([]);
    });
});

/** The foot under the comments of task 9, whose Send is pressed as it is drawn. */
function Foot({ useReview }: Pick<Page, "useReview">) {
    useReview(9).send();
    return null;
}

describe("comments, with the app ended", () => {
    const COMMENT = { path: "a.ts", line: 3, side: "new" as const, code: "let x;", text: "Why?" };
    const reviews = ({ useStore }: Page) => useStore.getState().reviews[9];

    /** Sends the comments of task 9, as its foot does. */
    function sendAll({ useStore, useReview }: Page) {
        // A store drawn on the server is its initial state.
        Object.assign(useStore.getInitialState(), useStore.getState());
        renderToStaticMarkup(createElement(Foot, { useReview }));
    }

    async function sent(host: Host = { session_send: undefined }) {
        const at: { page?: Page } = {};
        const [noting, seen] = notingAt(at, "session_send");
        const one = await page([], "session_send" in host ? noting : host);
        at.page = one;
        await one.listed();
        one.useStore.setState({ selectedSessionId: 4 });
        one.useStore.getState().comment(9, COMMENT);
        sendAll(one);
        await goOn();
        expect(asks(one, "session_send")).toHaveLength(1);
        return { one, seen };
    }

    it("are marked before they go out", async () => {
        const { one, seen } = await sent();
        const key = asks(one, "session_send")[0]?.headers["swarmed-press"];
        const [kept] = seen[0] ?? [];
        expect(kept?.place).toBe("1/comments/9");
        expect(JSON.parse(kept?.text ?? "")).toEqual({
            sent: [{ press: expect.objectContaining({ key }), comments: [COMMENT] }],
        });
    });

    it("are back as maybe sent, and gone once the host says that it has them", async () => {
        const { one } = await sent();
        const next = await page(one.end(), { press: DONE });
        expect(reviews(next)).toEqual([{ ...COMMENT, maybeSent: true }]);
        await next.listed();
        await goOn();
        expect(reviews(next)).toBeUndefined();
        expect(next.kept()).toEqual([]);
        expect(pressed(next)).toEqual([]);
    });

    it("are unmarked once the host says that it did not get them", async () => {
        const { one } = await sent();
        const next = await page(one.end(), { press: NOT_DONE });
        await next.listed();
        await goOn();
        expect(reviews(next)).toEqual([COMMENT]);
        expect(next.keptAt("1/comments/9")).toEqual({ comments: [COMMENT] });
    });

    it("stay marked where nobody knows, and are not asked after once more", async () => {
        const { one } = await sent();
        const next = await page(one.end(), { press: came({ press: "answer_gone" }) });
        await next.listed();
        await goOn();
        expect(reviews(next)).toEqual([{ ...COMMENT, maybeSent: true }]);
        const third = await page(next.end(), { press: DONE });
        await third.listed();
        await goOn();
        expect(reviews(third)).toEqual([{ ...COMMENT, maybeSent: true }]);
        expect(questions(third)).toEqual([]);
    });

    it("keep one that was made or changed since", async () => {
        const { one } = await sent();
        const next = await page(one.end(), { press: undefined });
        const { comment } = next.useStore.getState();
        comment(9, { ...COMMENT, line: 8, text: "And this?" });
        next.turns("hidden");
        await next.listed();
        await goOn();
        const third = await page(next.end(), { press: DONE });
        await third.listed();
        await goOn();
        expect(reviews(third)).toEqual([{ ...COMMENT, line: 8, text: "And this?" }]);
    });
});

describe("a waiting message that is taken back, with the app ended", () => {
    const WAITS = { id: 31, text: "Water the roses" } as QueuedMessage;
    const box = ({ useStore }: Page) => useStore.getState().drafts[4]?.text;

    it("is in the box, and leaves the queue by the next page", async () => {
        const queue = { body: [WAITS] };
        const at: { page?: Page } = {};
        const [host, seen] = notingAt(at, "session_queue_edit");
        const one = await page([], { ...host, session_queue: queue });
        at.page = one;
        await one.listed();
        void one.takeBack(one.api, 4, WAITS);
        await goOn();
        // Said before it is asked to leave.
        expect(JSON.parse(seen[0]?.[0]?.text ?? "")).toEqual({
            text: "Water the roses",
            leaving: [{ id: 31, text: "Water the roses" }],
        });
        const next = await page(one.end(), {
            session_queue: queue,
            session_queue_edit: { body: [] },
        });
        expect(box(next)).toBe("Water the roses");
        await next.listed();
        await goOn();
        const [out] = asks(next, "session_queue_edit");
        expect(JSON.parse(out?.body ?? "")).toMatchObject({ id: 4, message: 31, text: "" });
        expect(next.keptAt("1/message/4")).toEqual({ text: "Water the roses" });
        expect(next.useLeaving.getState()[4]).toEqual([]);
    });

    it("is left alone where the queue has another by its number", async () => {
        const kept = [
            {
                place: "1/message/4",
                text: JSON.stringify({ text: "Water the roses", leaving: [WAITS] }),
            },
        ];
        const other = { ...WAITS, text: "Another" };
        const next = await page(kept, { session_queue: { body: [other] } });
        await next.listed();
        await goOn();
        expect(asks(next, "session_queue_edit")).toEqual([]);
        expect(next.keptAt("1/message/4")).toEqual({ text: "Water the roses" });
    });
});
