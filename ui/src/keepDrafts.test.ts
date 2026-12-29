import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppDraft } from "./api/client";
import type { Project } from "./api/types";
import { LONGEST } from "./keepDrafts";
import { LIMITS } from "./keptDrafts";
import { type Host, type Page, pageWith } from "./testPages";

/** A repository with sessions 4 and 5 in tasks 9 and 10. */
const PROJECTS = [
    {
        name: "shop",
        tasks: [
            { id: 9, name: "one", sessions: [{ id: 4, task_id: 9, title: "", status: "idle" }] },
            { id: 10, name: "two", sessions: [{ id: 5, task_id: 10, title: "", status: "idle" }] },
        ],
    },
] as unknown as Project[];
const COMMENT = { path: "a.ts", line: 3, side: "new" as const, code: "let x;", text: "Why?" };

const page = (kept: AppDraft[] = [], host: Host = {}, projects = PROJECTS) =>
    pageWith(kept, projects, host);
const told = ({ app }: Page) => app.toldOf("draft").map(({ place, text }) => [place, text]);
const text = (words: string) => JSON.stringify({ text: words });
const draftOf = ({ useStore }: Page, id: number) => useStore.getState().drafts[id];
/** What is done in one step is over, and no time went by. */
const step = () => Promise.resolve().then(() => Promise.resolve());

beforeEach(() => {
    vi.useFakeTimers();
});
afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
});

describe("what is typed", () => {
    it("is said to the app, which was told first that the page took over what it had", async () => {
        const one = await page();
        one.useStore.getState().editDraft(4, { text: "half a thought" });
        expect(told(one)).toEqual([]);
        vi.advanceTimersByTime(LONGEST);
        expect(told(one)).toEqual([["1/message/4", text("half a thought")]]);
        const kinds = one.app.told.map(({ type }) => type);
        expect(kinds.filter((type) => /^(hello|drafts?)$/.test(type))).toEqual([
            "hello",
            "drafts",
            "draft",
        ]);
    });

    it("goes out a while after the first letter, however fast one types on", async () => {
        const one = await page();
        for (const letters of ["a", "ab", "abc", "abcd"]) {
            one.useStore.getState().editDraft(4, { text: letters });
            vi.advanceTimersByTime(LONGEST / 3);
        }
        expect(told(one)).toEqual([["1/message/4", text("abc")]]);
        vi.advanceTimersByTime(LONGEST);
        expect(told(one).at(-1)).toEqual(["1/message/4", text("abcd")]);
    });

    it("goes out at once as the page is hidden, and as it is asked for", async () => {
        const one = await page();
        one.useStore.getState().editDraft(4, { text: "on my way" });
        one.turns("hidden");
        expect(told(one)).toHaveLength(1);
        one.useStore.getState().editDraft(4, { text: "on my way out" });
        one.turns("visible");
        expect(told(one)).toHaveLength(1);
        one.handOverDrafts();
        expect(told(one)).toHaveLength(2);
        // Nothing is new since.
        vi.advanceTimersByTime(LONGEST * 2);
        expect(told(one)).toHaveLength(2);
    });

    it("goes out before a press, and only then does that", async () => {
        const one = await page();
        one.useStore.getState().editDraft(5, { text: "for another" });
        void one.api.sessionSend(4, "hello").catch(() => undefined);
        await vi.advanceTimersByTimeAsync(LONGEST / 3);
        const order = one.app.told.flatMap((says) => {
            const press = says.type === "ask" && says.path.endsWith("/session_send");
            return says.type === "draft" ? ["draft"] : press ? ["press"] : [];
        });
        expect(order).toEqual(["draft", "press"]);
    });

    it("goes out before the phone's photo chooser opens, behind which the app may end", async () => {
        const one = await page();
        const before: unknown[] = [];
        const field = Object.assign(new EventTarget(), {
            setAttribute: () => undefined,
            remove: () => undefined,
            click: () => before.push(...told(one)),
        });
        vi.stubGlobal("document", {
            createElement: () => field,
            body: { append: () => undefined },
        });
        vi.stubGlobal("window", new EventTarget());
        const { choosePhotos } = await import("./phone/AddPhotos");
        one.useStore.getState().editDraft(4, { text: "It looks like this" });
        choosePhotos("camera", () => undefined);
        expect(before).toEqual([["1/message/4", text("It looks like this")]]);
        field.dispatchEvent(new Event("cancel"));
    });

    it("is said to be gone at once where it was cleared, with no time in between", async () => {
        const one = await page([{ place: "1/message/4", text: text("half") }]);
        one.useStore.getState().editDraft(4, { text: "" });
        await step();
        expect(told(one)).toEqual([["1/message/4", undefined]]);
    });

    it("that moves from New into a session is never at neither of them", async () => {
        const one = await page([{ place: "1/new-task/shop", text: text("Plant a hedge") }]);
        const { editNewWords, editDraft } = one.useStore.getState();
        editNewWords({ home: "shop" }, { text: "" });
        editDraft(4, { text: "Plant a hedge" });
        await step();
        expect(told(one)).toEqual([
            ["1/message/4", text("Plant a hedge")],
            ["1/new-task/shop", undefined],
        ]);
    });

    it("is not said where nothing of it changed, as with a session that is only shown", async () => {
        const one = await page([{ place: "1/message/4", text: '{"text":"half","mood":"sunny"}' }]);
        await one.listed();
        one.useStore.setState({ selectedSessionId: 4 });
        one.turns("hidden");
        vi.advanceTimersByTime(LONGEST * 2);
        // A newer page's field stays with it for as long as nobody types there.
        expect(told(one)).toEqual([]);
        one.useStore.getState().editDraft(4, { text: "half of it" });
        vi.advanceTimersByTime(LONGEST);
        expect(told(one)).toEqual([["1/message/4", text("half of it")]]);
    });

    it("is handed to no app that does not offer to keep it, nor told anything", async () => {
        const one = await pageWith([{ place: "1/message/4", text: text("old") }], PROJECTS, {}, []);
        expect(draftOf(one, 4)).toBeUndefined();
        one.useStore.getState().editDraft(4, { text: "half" });
        one.turns("hidden");
        vi.advanceTimersByTime(LONGEST * 2);
        expect(one.app.told.map(({ type }) => type)).not.toContain("drafts");
        expect(told(one)).toEqual([]);
        expect(one.useKept.getState().keeps).toBe(false);
    });

    it("is stored by the page itself nowhere, neither in the app nor in a browser", async () => {
        const touched = vi.fn();
        const storage = new Proxy({}, { get: touched, set: touched, has: touched });
        vi.stubGlobal("localStorage", storage);
        vi.stubGlobal("sessionStorage", storage);
        vi.stubGlobal("indexedDB", storage);
        vi.stubGlobal("caches", storage);
        const one = await page();
        const { app: _, ...remote } = one.api.remote ?? {};
        const browser = { ...one.api, remote } as typeof one.api;
        for (const api of [one.api, browser]) {
            touched.mockClear();
            const stop = one.keepDrafts(
                api,
                Object.assign(new EventTarget(), { visibilityState: "visible" as const }),
            );
            one.useStore.getState().editDraft(4, { text: `half ${api === browser}` });
            one.useStore.getState().comment(9, COMMENT);
            vi.advanceTimersByTime(LONGEST);
            one.handOverDrafts();
            stop();
            expect(touched).not.toHaveBeenCalled();
        }
    });

    it("is handed over by no page in a browser", async () => {
        const one = await page();
        // The page's own app is let go of, and the same page is one in a browser.
        const { app: _, ...remote } = one.api.remote ?? {};
        const around = Object.assign(new EventTarget(), { visibilityState: "hidden" as const });
        const listened = vi.spyOn(around, "addEventListener");
        vi.resetModules();
        const { keepDrafts, handOverDrafts } = await import("./keepDrafts");
        const { useStore } = await import("./store");
        const { useKept } = await import("./keptNotes");
        const stop = keepDrafts({ ...one.api, remote } as typeof one.api, around);
        useStore.getState().editDraft(4, { text: "half" });
        handOverDrafts();
        vi.advanceTimersByTime(LONGEST);
        expect(told(one)).toEqual([]);
        expect(listened).not.toHaveBeenCalled();
        expect(useKept.getState()).toMatchObject({ keeps: false });
        stop();
    });
});

describe("text that is back in the next page", () => {
    it("is in the box, in New and on the lines it was typed for, and at no other", async () => {
        const one = await page();
        const { editDraft, editNewWords, linkIssue, comment } = one.useStore.getState();
        const paste = Array.from({ length: 40 }, (_, at) => `line ${at}`).join("\n");
        const typed = `See ${one.tokenFor(paste)} there`;
        editDraft(4, { text: typed, files: ["/a b"] });
        editNewWords({ home: "shop" }, { text: "Plant a hedge" });
        const issue = { number: 7, tracker_issue: null, title: "A hedge", prompt: "Plant" };
        linkIssue("shop", issue);
        editNewWords({ home: "shop", task: 10 }, { text: "Water it" });
        comment(9, COMMENT);
        one.turns("hidden");
        const next = await page(one.end());
        // Before the host said anything, and before anything is drawn.
        const now = next.useStore.getState();
        expect(Object.keys(now.drafts)).toEqual(["4"]);
        expect(now.drafts[4]?.files).toEqual(["/a b"]);
        // The paste stands behind a token again, and goes out in full.
        expect(now.drafts[4]?.text).not.toContain("line 7");
        expect(next.expandTokens(now.drafts[4]?.text ?? "")).toBe(one.expandTokens(typed));
        expect(Object.entries(now.newTaskDrafts).map(([at, { text }]) => [at, text])).toEqual([
            ["shop", "Plant a hedge"],
        ]);
        expect(now.newTaskIssues).toEqual({ shop: issue });
        expect(Object.entries(now.newSessionDrafts).map(([at, { text }]) => [at, text])).toEqual([
            ["10", "Water it"],
        ]);
        expect(now.reviews).toEqual({ 9: [COMMENT] });
        await next.listed();
        expect(next.useStore.getState().drafts).toEqual(now.drafts);
        expect(told(next)).toEqual([]);
    });

    it("has New stand where its words are, once the host said what it lists", async () => {
        const at = async (kept: Record<string, object>, chosen: { home: string } | null = null) => {
            const texts = Object.entries(kept);
            const one = await page(
                texts.map(([place, words]) => ({ place, text: JSON.stringify(words) })),
            );
            one.useStore.setState({ phoneNew: chosen });
            await one.listed();
            await step();
            return one.useStore.getState().phoneNew;
        };
        const words = { text: "Plant a hedge" };
        expect(await at({ "1/new-task/shop": words })).toEqual({ home: "shop" });
        expect(await at({ "1/new-session/10": words })).toEqual({ home: "shop", task: 10 });
        // Not at a place that is gone, nor for other text, nor where the user chose one.
        expect(await at({ "1/new-task/gone": words, "1/new-session/78": words })).toBeNull();
        expect(await at({ "1/message/4": words })).toBeNull();
        expect(await at({ "1/new-task/shop": words }, { home: ".chats" })).toEqual({
            home: ".chats",
        });
        // Of several, where they can be started, and not where that is still to be found out.
        const press = { command: "task_start", key: "k", run: "r", at: Date.now() };
        const start = { press, name: "plant-hedge" };
        expect(
            await at({ "1/new-task/shop": { ...words, start }, "1/new-session/10": words }),
        ).toEqual({ home: "shop", task: 10 });
    });

    it("says how many photos are gone, until the box is written in", async () => {
        const one = await page();
        const image = { key: "k", name: "a.jpg" } as never;
        one.useStore
            .getState()
            .editDraft(4, { text: "Look", images: [image], making: [{ id: 1 }] });
        one.turns("hidden");
        expect(one.kept()).toEqual([
            { place: "1/message/4", text: JSON.stringify({ text: "Look", photos: 2 }) },
        ]);
        const next = await page(one.end());
        const said = () =>
            next.photosGone(next.useKept.getState(), "1/message/4", draftOf(next, 4));
        expect(said()).toBe(2);
        // Ended again before anybody looked, it is said by the page after that.
        const third = await page(next.end());
        expect(third.photosGone(third.useKept.getState(), "1/message/4", draftOf(third, 4))).toBe(
            2,
        );
        next.useStore.getState().editDraft(4, { text: "Look here" });
        expect(said()).toBe(0);
        next.turns("hidden");
        expect(next.keptAt("1/message/4")).toEqual({ text: "Look here" });
    });

    it("is not there for photos alone, which are not kept", async () => {
        const one = await page();
        one.useStore.getState().editDraft(4, { images: [{ key: "k" } as never] });
        one.turns("hidden");
        expect(one.kept()).toEqual([]);
    });

    it("has a comment without the line of a file that git ignores", async () => {
        const one = await page();
        one.useStore.getState().comment(9, { ...COMMENT, code: "TOKEN=hunter2", unquoted: true });
        one.turns("hidden");
        expect(JSON.stringify(one.app.told)).not.toContain("hunter2");
        const next = await page(one.end());
        expect(next.useStore.getState().reviews[9]).toEqual([
            { ...COMMENT, code: "", unquoted: true },
        ]);
    });

    it("comes by itself where the page cannot read another, which is left as it is", async () => {
        const strange: AppDraft[] = [
            { place: "2/message/4", text: text("of a newer page") },
            { place: "1/song/4", text: "la la" },
            { place: "1/message/5", text: '{"text":' },
            { place: "1/comments/9", text: '{"comments":[{}]}' },
        ];
        const one = await page([...strange, { place: "1/message/4", text: text("half") }]);
        expect(draftOf(one, 4)?.text).toBe("half");
        expect(draftOf(one, 5)).toBeUndefined();
        await one.listed();
        one.useStore.getState().editDraft(4, { text: "" });
        one.turns("hidden");
        expect(one.kept()).toEqual(strange);
        // Typed there anew, it gives way.
        one.useStore.getState().editDraft(5, { text: "new" });
        one.turns("hidden");
        expect(one.keptAt("1/message/5")).toEqual({ text: "new" });
    });

    it("never keeps the page from starting, nor tells anybody what was thrown", async () => {
        const logs = (["error", "warn", "log", "info", "debug"] as const).map((kind) =>
            vi.spyOn(console, kind),
        );
        const one = await page();
        const fine = one.api.remote?.app;
        if (!(one.api.remote && fine)) {
            throw new Error("a page in the app has one");
        }
        const thrown = () => {
            throw new Error("half a secret thought");
        };
        vi.resetModules();
        const { keepDrafts, handOverDrafts } = await import("./keepDrafts");
        const { useStore } = await import("./store");
        const report = vi.spyOn(useStore.getState(), "report");
        const around = Object.assign(new EventTarget(), { visibilityState: "visible" as const });
        for (const broken of ["drafts", "takeDrafts", "keepDraft"] as const) {
            const app = { ...fine, said: () => true, [broken]: thrown };
            const stop = keepDrafts({ ...one.api, remote: { ...one.api.remote, app } }, around);
            useStore.getState().editDraft(4, { text: `half ${broken}` });
            handOverDrafts();
            vi.advanceTimersByTime(LONGEST);
            stop();
        }
        expect(useStore.getState().drafts[4]?.text).toBe("half keepDraft");
        expect(report).not.toHaveBeenCalled();
        for (const log of logs) {
            expect(log).not.toHaveBeenCalled();
        }
    });
});

describe("text of what the host no longer lists", () => {
    const KEPT: AppDraft[] = [
        { place: "1/message/4", text: text("stays") },
        { place: "1/message/77", text: text("of a session that is gone") },
        { place: "1/new-session/78", text: text("of a task that is gone") },
        { place: "1/new-task/gone", text: text("of a repository that is gone") },
        { place: "1/comments/78", text: JSON.stringify({ comments: [COMMENT] }) },
    ];

    it("goes once the host said what it lists, and with it from the app", async () => {
        const one = await page(KEPT);
        expect(Object.keys(one.useStore.getState().drafts)).toEqual(["4", "77"]);
        await one.listed();
        await step();
        expect(one.kept()).toEqual([KEPT[0]]);
        const { drafts, newSessionDrafts, newTaskDrafts, reviews } = one.useStore.getState();
        expect(Object.keys(drafts)).toEqual(["4"]);
        expect([newSessionDrafts, newTaskDrafts, reviews]).toEqual([{}, {}, {}]);
    });

    it("stays for as long as the host has not answered, or only refuses", async () => {
        const host: Host = { overview: "failed" };
        const one = await page(KEPT, host);
        await one.listed();
        host.overview = { status: 500, body: { error: "not now" } };
        await one.listed();
        vi.advanceTimersByTime(3 * 24 * 60 * 60 * 1000);
        expect(one.end()).toEqual(KEPT);
        expect(Object.keys(one.useStore.getState().drafts)).toEqual(["4", "77"]);
    });

    it("goes as its session is removed while the page is there", async () => {
        const one = await page(KEPT.slice(0, 1));
        await one.listed();
        const [shop] = PROJECTS;
        const without = [{ ...shop, tasks: shop?.tasks.slice(1) }] as Project[];
        const host: Host = { overview: { body: without } };
        const next = await page(one.end(), host);
        host.overview = { body: PROJECTS };
        await next.listed();
        expect(next.kept()).toHaveLength(1);
        host.overview = { body: without };
        await next.listed();
        await step();
        expect(next.kept()).toEqual([]);
    });
});

describe("text that does not fit", () => {
    const LONG = "x".repeat(LIMITS.text);
    const unkept = ({ useKept }: Page) => [...useKept.getState().unkept];

    it("is not kept, and neither is an older one there: the box says so until it fits", async () => {
        const one = await page([{ place: "1/message/4", text: text("short") }]);
        one.useStore.getState().editDraft(4, { text: LONG });
        one.turns("hidden");
        expect(one.kept()).toEqual([]);
        expect(unkept(one)).toEqual(["1/message/4"]);
        one.useStore.getState().editDraft(4, { text: "short again" });
        one.turns("hidden");
        expect(one.keptAt("1/message/4")).toEqual({ text: "short again" });
        expect(unkept(one)).toEqual([]);
    });

    it("counts what this page cannot read, and has room as other text goes", async () => {
        const others = Array.from({ length: 4 }, (_, at) => ({
            place: at === 0 ? "7/song/1" : `1/message/${at + 10}`,
            text: at === 0 ? "l".repeat(LIMITS.text) : text("x".repeat(LIMITS.text - 11)),
        }));
        const one = await page(others);
        one.useStore.getState().editDraft(4, { text: "one more" });
        one.turns("hidden");
        expect(one.keptAt("1/message/4")).toBeUndefined();
        expect(unkept(one)).toEqual(["1/message/4"]);
        one.useStore.getState().editDraft(11, { text: "" });
        await step();
        expect(one.keptAt("1/message/4")).toEqual({ text: "one more" });
        expect(unkept(one)).toEqual([]);
    });
});

describe("text that cannot be handed over", () => {
    const unkept = ({ useKept }: Page) => [...useKept.getState().unkept];
    const OLDER = { place: "1/message/4", text: text("older") };

    it("keeps no other from it, and is not kept: the box says so until it can be", async () => {
        const one = await page([OLDER]);
        one.useStore.getState().editDraft(5, { text: "for another" });
        one.useStore.getState().comment(9, COMMENT);
        const broken = Object.defineProperty({ ...draftOf(one, 4), text: "newer" }, "images", {
            get: () => {
                throw new Error("half a secret thought");
            },
        }) as NonNullable<ReturnType<typeof draftOf>>;
        one.useStore.setState(({ drafts }) => ({ drafts: { ...drafts, 4: broken } }));
        one.turns("hidden");
        expect(one.keptAt("1/message/5")).toEqual({ text: "for another" });
        expect(one.keptAt("1/comments/9")).toBeDefined();
        expect(one.keptAt("1/message/4")).toBeUndefined();
        expect(unkept(one)).toEqual(["1/message/4"]);
        const mended = { text: "newer", images: [], files: [] };
        one.useStore.setState(({ drafts }) => ({ drafts: { ...drafts, 4: mended } }));
        one.turns("hidden");
        expect(one.keptAt("1/message/4")).toEqual({ text: "newer" });
        expect(unkept(one)).toEqual([]);
    });

    it("has its older text removed as soon as the app takes something again", async () => {
        const one = await page([OLDER]);
        const app = one.api.remote?.app;
        if (!app) {
            throw new Error("a page in the app has one");
        }
        const refused = vi.spyOn(app, "keepDraft").mockImplementation(() => {
            throw new Error("half a secret thought");
        });
        one.useStore.getState().editDraft(4, { text: "newer" });
        one.turns("hidden");
        expect(one.keptAt("1/message/4")).toEqual({ text: "older" });
        expect(unkept(one)).toEqual(["1/message/4"]);
        refused.mockRestore();
        one.useStore.getState().editDraft(4, { text: "" });
        await step();
        expect(one.kept()).toEqual([]);
        expect(unkept(one)).toEqual([]);
    });
});
