import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { HELLO, type Script, TestApp, testPage } from "../testApp";
import { appPort, bridgeTransport, CHOOSE_WITHIN, pageAround } from "./bridge";
import { PIECE, UNDER_WAY } from "./bridgeMessages";

const FINGERPRINT = "bb".repeat(32);
const NAMED = { "Swarmed-Press": "7788".repeat(8), "Swarmed-Run": "9900".repeat(4) };
const PRESS = { method: "POST", headers: NAMED, body: "{}" };
/** What a newer app would add for unsent text, and for agents' views. */
const BRINGS = "Unsent text that stays when Android ends the app";
const VIEWS = "Agents' views and MCP apps";
const NOTICES = "Notices on a locked phone";
const SHARE = "Sharing from other apps";
/** All that brings the user something, by the names of the offers. */
const ALL = ["views", "photos", "drafts", "notices", "share"];

/** A page in an app that answers by `script`. */
function inApp(script?: Script) {
    const app = new TestApp(script);
    const { page, show, opened, doors } = testPage();
    return { app, show, opened, doors, transport: bridgeTransport(app, page) };
}

/** Lets everything happen that waits for nothing but its turn. */
const settle = () => new Promise((done) => setTimeout(done, 0));

/** The same once the app has said its first word. */
async function greeted(script?: Script) {
    const one = inApp(script);
    await settle();
    return one;
}

/** What the app was told that a newer one would add, line by line. */
const added = (app: TestApp) => app.toldOf("newer").flatMap(({ text }) => text.split("\n"));

/** `asked`, with a rejection noted at once, as an assertion after a while would come too late. */
function noted<T>(asked: Promise<T>): Promise<T> {
    asked.catch(() => undefined);
    return asked;
}

describe("the first word", () => {
    it("is all the page says until the app has answered it", async () => {
        const { app, transport } = inApp({ hello: null });
        void transport.fetch("/api");
        void transport.fetch("/api/events");
        transport.app?.layers(1);
        transport.app?.layers(2);
        await settle();
        expect(app.told).toEqual([{ type: "hello", speaks: [1] }]);
        app.says(HELLO);
        expect(app.told.slice(1)).toEqual([
            { type: "newer", text: expect.any(String) },
            { type: "layers", open: 2 },
            { type: "ask", id: 1, method: "GET", path: "/api", headers: {}, pieces: 0 },
            { type: "ask", id: 2, method: "GET", path: "/api/events", headers: {}, pieces: 0 },
        ]);
    });

    it("names nothing for an app that brings all, and never that one keeps no look", () => {
        const { app } = inApp({ hello: null });
        app.says({ ...HELLO, offers: ALL });
        expect(app.toldOf("newer")).toEqual([]);
    });

    it("names what a newer app brings in words that the app shows", async () => {
        const { app } = await greeted({ hello: { ...HELLO, offers: [] } });
        const texts = app.toldOf("newer").map((said) => String(said.text));
        const lines = texts.flatMap((text) => text.split("\n"));
        expect(lines.length).toBeGreaterThan(0);
        expect(lines.length).toBeLessThanOrEqual(4);
        for (const line of lines) {
            expect(line).toMatch(/^[\p{L}\d '’,\-()&]{1,48}$/u);
        }
    });

    it("never has sent what was given up before it", async () => {
        const { app, transport } = inApp({ hello: null });
        const given = new AbortController();
        const asked = noted(transport.fetch("/api/events", { signal: given.signal }));
        given.abort();
        await expect(asked).rejects.toBe(given.signal.reason);
        await expect(transport.fetch("/api", { signal: given.signal })).rejects.toBeDefined();
        app.says(HELLO);
        await settle();
        expect(app.toldOf("ask")).toEqual([]);
        expect(app.toldOf("stop")).toEqual([]);
    });

    it.each([null, 2, 0])(
        "has every ask fail and nothing more said with %s picked",
        async (picked) => {
            const { app, transport } = inApp({ hello: { ...HELLO, picked } });
            const before = noted(transport.fetch("/api"));
            transport.app?.layers(1);
            await expect(before).rejects.toBeInstanceOf(TypeError);
            await expect(transport.fetch("/api")).rejects.toBeInstanceOf(TypeError);
            transport.app?.layers(2);
            app.says({ type: "piece", id: 1, text: "", last: true });
            expect(app.told).toEqual([{ type: "hello", speaks: [1] }]);
        },
    );

    it("counts once", async () => {
        const { app, transport } = await greeted();
        app.says({ ...HELLO, host: { name: "Another", colour: "green" }, offers: ["views"] });
        expect(transport.app?.host()).toEqual(HELLO.host);
        expect(transport.app?.offers("views")).toBe(false);
        expect(app.toldOf("newer")).toHaveLength(1);
    });
});

describe("the phone's clock", () => {
    it("is there with the app's first word, and stays what that said", () => {
        const { app, transport } = inApp({ hello: null });
        expect(transport.app?.clock()).toBeNull();
        const seen = vi.fn(() => transport.app?.clock());
        transport.app?.onSaid(seen);
        app.says({ ...HELLO, clock: 24 });
        app.says({ ...HELLO, clock: 12 });
        expect(seen.mock.results.map(({ value }) => value)).toEqual([24]);
        expect(transport.app?.clock()).toBe(24);
    });

    it("is none with an app that says nothing of it", async () => {
        const { transport } = await greeted();
        expect(transport.app?.clock()).toBeNull();
    });
});

describe("the look", () => {
    const KEPT = { text: "the look", background: "#1a1420" };
    const KEEPS = { ...HELLO, offers: ["look"] };

    it("is there with the app's first word, and for those who are told of that", () => {
        const { app, transport } = inApp({ hello: null });
        expect(transport.app?.look()).toBeNull();
        const seen = vi.fn(() => transport.app?.look());
        transport.app?.onSaid(seen);
        app.says({ ...KEEPS, look: KEPT });
        expect(seen).toHaveReturnedWith(KEPT);
    });

    it("goes to the app only where it is another than that has", async () => {
        const { app, transport } = await greeted({ hello: { ...KEEPS, look: KEPT } });
        transport.app?.keepLook({ ...KEPT });
        expect(app.toldOf("look")).toEqual([]);
        transport.app?.keepLook({ ...KEPT, background: "#ffffff" });
        transport.app?.keepLook({ ...KEPT, background: "#ffffff" });
        transport.app?.keepLook({ text: "another", background: null });
        expect(app.toldOf("look")).toEqual([
            { type: "look", text: "the look", background: "#ffffff" },
            { type: "look", text: "another" },
        ]);
    });

    it("is never said to an app that does not offer to keep it", async () => {
        const { app, transport } = await greeted();
        transport.app?.keepLook(KEPT);
        expect(app.toldOf("look")).toEqual([]);
        expect(transport.app?.look()).toBeNull();
    });
});

describe("drafts", () => {
    const KEPT = { place: "1/message/12", text: "the roses" };
    const KEEPS = { ...HELLO, offers: ["drafts"] };

    it("are there with the app's first word, and for those who are told of that", () => {
        const { app, transport } = inApp({ hello: null });
        expect(transport.app?.drafts()).toEqual([]);
        const seen = vi.fn(() => transport.app?.drafts());
        transport.app?.onSaid(seen);
        app.says({ ...KEEPS, drafts: [KEPT, { place: 7, text: "" }, "broken", { place: "1" }] });
        expect(seen).toHaveReturnedWith([KEPT]);
    });

    it("are taken over, handed over and taken away as the page says", async () => {
        const { app, transport } = await greeted({ hello: KEEPS });
        transport.app?.takeDrafts();
        transport.app?.keepDraft(KEPT.place, KEPT.text);
        transport.app?.keepDraft(KEPT.place, null);
        expect(app.told.slice(-3)).toEqual([
            { type: "drafts" },
            { type: "draft", ...KEPT },
            { type: "draft", place: KEPT.place },
        ]);
    });

    it("are never said to an app that does not keep them, which is told what it lacks", async () => {
        const { app, transport } = await greeted();
        transport.app?.takeDrafts();
        transport.app?.keepDraft(KEPT.place, KEPT.text);
        expect(app.toldOf("drafts")).toEqual([]);
        expect(app.toldOf("draft")).toEqual([]);
        expect(added(app)).toContain(BRINGS);
        const keeps = await greeted({ hello: KEEPS });
        expect(added(keeps.app)).not.toContain(BRINGS);
    });

    it("can be handed over right before a press goes out, and before no other ask", async () => {
        const { app, transport } = await greeted({ hello: KEEPS });
        transport.app?.onPress(() => transport.app?.keepDraft(KEPT.place, KEPT.text));
        void transport.fetch("/api/call/session_events", { method: "POST", body: "{}" });
        void transport.fetch("/api/press", { method: "POST", headers: NAMED });
        expect(app.toldOf("draft")).toEqual([]);
        void transport.fetch("/api/call/session_send", PRESS);
        expect(app.told.slice(-3)).toEqual([
            { type: "draft", ...KEPT },
            expect.objectContaining({ type: "ask", path: "/api/call/session_send" }),
            { type: "piece", id: 3, text: "{}", last: true },
        ]);
    });
});

describe("an ask", () => {
    it("names its headers in lower case, and comes with its body in pieces", async () => {
        const { app, transport } = await greeted();
        const body = JSON.stringify({ text: "🌹".repeat(PIECE) });
        const headers = { "Content-Type": "application/json", ...NAMED };
        void transport.fetch("/api/call/session_send", { method: "POST", headers, body });
        expect(app.toldOf("ask")).toEqual([
            {
                type: "ask",
                id: 1,
                method: "POST",
                path: "/api/call/session_send",
                headers: {
                    "content-type": "application/json",
                    "swarmed-press": NAMED["Swarmed-Press"],
                    "swarmed-run": NAMED["Swarmed-Run"],
                },
                pieces: 3,
            },
        ]);
        expect(app.toldOf("piece").map(({ last }) => last)).toEqual([false, false, true]);
        expect(app.asked[0]?.body).toBe(body);
    });

    it("has the answer with its status, its headers and its body", async () => {
        const { app, transport } = await greeted();
        const asked = transport.fetch("/api");
        app.answers(1, 422, { "Content-Type": "application/json", "Cache-Control": "no-store" });
        app.sends(1, ['{"error":"no ', 'roses 🌹"', "}", ""], true);
        const response = await asked;
        expect(response.status).toBe(422);
        expect(response.headers.get("content-type")).toBe("application/json");
        expect(await response.json()).toEqual({ error: "no roses 🌹" });
    });

    it("may have a body of nothing, or no body", async () => {
        const { app, transport } = await greeted();
        const empty = transport.fetch("/api");
        app.answers(1);
        app.sends(1, [""], true);
        expect(await (await empty).text()).toBe("");
        const none = transport.fetch("/api");
        app.answers(2, 204);
        app.sends(2, [""], true);
        expect((await none).body).toBeNull();
        expect(app.toldOf("took")).toEqual([
            { type: "took", id: 1, pieces: 1 },
            { type: "took", id: 2, pieces: 1 },
        ]);
    });

    it("keeps to its own answer, whatever comes in between", async () => {
        const { app, transport } = await greeted();
        const first = transport.fetch("/api");
        const second = transport.fetch("/api");
        app.answers(2);
        app.sends(2, ["two, "]);
        app.answers(1);
        app.sends(1, ["one, "]);
        app.sends(2, ["two"], true);
        app.sends(1, ["one"], true);
        expect(await (await first).text()).toBe("one, one");
        expect(await (await second).text()).toBe("two, two");
    });

    it("goes by the first head of its answer", async () => {
        const { app, transport } = await greeted();
        const asked = transport.fetch("/api");
        app.answers(1);
        const response = await asked;
        const text = noted(response.text());
        // It is being read by now, and goes on.
        app.answers(1, 500);
        app.sends(1, ["whole"], true);
        expect(response.status).toBe(200);
        expect(await text).toBe("whole");
    });
});

describe("the pieces under way", () => {
    const twenty = Array.from({ length: 20 }, (_, at) => `${at} `);

    it("are taken one by one, as they are read", async () => {
        const { app, transport } = await greeted();
        const asked = transport.fetch("/api/events");
        app.answers(1);
        app.sends(1, twenty);
        const reader = (await asked).body?.getReader();
        await settle();
        expect(app.toldOf("took")).toEqual([]);
        expect(app.waiting(1)).toBe(20 - UNDER_WAY);
        const texts: string[] = [];
        for (const read of [1, 2, 3]) {
            const { value } = (await reader?.read()) ?? {};
            texts.push(new TextDecoder().decode(value));
            await settle();
            expect(app.toldOf("took")).toHaveLength(read);
            expect(app.waiting(1)).toBe(20 - UNDER_WAY - read);
        }
        expect(texts).toEqual(["0 ", "1 ", "2 "]);
    });

    it("hold up no other answer where one is not read", async () => {
        const { app, transport } = await greeted();
        void transport.fetch("/api/events");
        const other = transport.fetch("/api");
        app.answers(1);
        app.sends(1, twenty);
        app.answers(2);
        app.sends(2, twenty, true);
        expect(await (await other).text()).toBe(twenty.join(""));
        expect(app.waiting(1)).toBe(20 - UNDER_WAY);
    });

    it("reach a reader who was there first", async () => {
        const { app, transport } = await greeted();
        const asked = transport.fetch("/api/events");
        app.answers(1);
        const reader = (await asked).body?.getReader();
        const read = reader?.read();
        await settle();
        app.sends(1, ["at last"]);
        expect(new TextDecoder().decode((await read)?.value)).toBe("at last");
    });
});

describe("an ask that is given up", () => {
    it("is stopped once, and rejects", async () => {
        const { app, transport } = await greeted();
        const given = new AbortController();
        const asked = noted(transport.fetch("/api/events", { signal: given.signal }));
        given.abort();
        given.abort();
        await expect(asked).rejects.toBe(given.signal.reason);
        app.answers(1);
        expect(app.toldOf("stop")).toEqual([{ type: "stop", id: 1 }]);
    });

    it("has a reader fail that is still at it, and takes what nobody reads", async () => {
        const { app, transport } = await greeted();
        const given = new AbortController();
        const asked = transport.fetch("/api/events", { signal: given.signal });
        app.answers(1);
        app.sends(
            1,
            Array.from({ length: 20 }, () => "more"),
        );
        const reader = (await asked).body?.getReader();
        await reader?.read();
        await settle();
        given.abort();
        await expect(reader?.read()).rejects.toBe(given.signal.reason);
        expect(app.toldOf("stop")).toHaveLength(1);
        // An app that was not done with it yet holds nothing for good.
        await vi.waitFor(() => expect(app.waiting(1)).toBe(0));
        expect(app.toldOf("took")).toHaveLength(20);
    });

    it("is stopped too as its reader leaves", async () => {
        const { app, transport } = await greeted();
        const asked = transport.fetch("/api/events");
        app.answers(1);
        app.sends(1, ["one", "two"]);
        await (await asked).body?.cancel();
        expect(app.toldOf("stop")).toEqual([{ type: "stop", id: 1 }]);
        expect(app.toldOf("took")).toHaveLength(2);
    });

    it("is not stopped any more once all of it was read", async () => {
        const { app, transport } = await greeted();
        const given = new AbortController();
        const asked = transport.fetch("/api", { signal: given.signal });
        app.answers(1);
        app.sends(1, ["all"], true);
        expect(await (await asked).text()).toBe("all");
        given.abort();
        expect(app.toldOf("stop")).toEqual([]);
    });

    it("is never stopped if it is a press, before its answer or in it", async () => {
        const { app, transport } = await greeted();
        const given = new AbortController();
        const init = { ...PRESS, signal: given.signal };
        const first = noted(transport.fetch("/api/call/session_send", init));
        const second = transport.fetch("/api/call/session_send", init);
        app.answers(2);
        app.sends(2, ["nu"]);
        const text = noted((await second).text());
        given.abort();
        await expect(first).rejects.toBe(given.signal.reason);
        await expect(text).rejects.toBe(given.signal.reason);
        expect(app.toldOf("stop")).toEqual([]);
        // The app has the answers all the same, and gets rid of them.
        app.answers(1);
        app.sends(1, ["null"], true);
        app.sends(2, ["ll"], true);
        expect(app.toldOf("took").map(({ id }) => id)).toEqual([2, 1, 2]);
    });

    it.each([
        ["the question after a press", "/api/press", PRESS],
        ["a call without a name", "/api/call/session_mark_read", { method: "POST", body: "{}" }],
    ])("is stopped if it is %s", async (_, path, init) => {
        const { app, transport } = await greeted();
        const given = new AbortController();
        const asked = noted(transport.fetch(path, { ...init, signal: given.signal }));
        given.abort();
        await expect(asked).rejects.toBeDefined();
        expect(app.toldOf("stop")).toEqual([{ type: "stop", id: 1 }]);
    });
});

describe("an ask that fails", () => {
    it("rejects before its answer", async () => {
        const { app, transport } = await greeted();
        const asked = noted(transport.fetch("/api"));
        app.says({ type: "failed", id: 1 });
        await expect(asked).rejects.toBeInstanceOf(TypeError);
        app.sends(1, ["late"], true);
        expect(app.toldOf("took")).toHaveLength(1);
        expect(app.toldOf("stop")).toEqual([]);
    });

    it("breaks its body off after that", async () => {
        const { app, transport } = await greeted();
        const asked = transport.fetch("/api");
        app.answers(1);
        app.sends(1, ["half"]);
        const text = noted((await asked).text());
        app.says({ type: "failed", id: 1 });
        await expect(text).rejects.toBeInstanceOf(TypeError);
        expect(app.toldOf("stop")).toEqual([]);
    });

    it.each([
        ["no status", { type: "answer", id: 1, headers: {} }],
        ["a status below any", { type: "answer", id: 1, status: 101, headers: {} }],
        ["a status above any", { type: "answer", id: 1, status: 600, headers: {} }],
        ["a header of two lines", { type: "answer", id: 1, status: 200, headers: { a: "b\nc" } }],
        ["a header without a name", { type: "answer", id: 1, status: 200, headers: { "": "b" } }],
    ])("does so on an answer with %s, and is stopped", async (_, answer) => {
        const { app, transport } = await greeted();
        const asked = noted(transport.fetch("/api"));
        const other = transport.fetch("/api");
        expect(() => app.says(answer)).not.toThrow();
        await expect(asked).rejects.toBeInstanceOf(TypeError);
        app.sends(1, ["the rest"], true);
        expect(app.toldOf("took")).toHaveLength(1);
        expect(app.toldOf("stop")).toEqual([{ type: "stop", id: 1 }]);
        app.answers(2);
        app.sends(2, ["whole"], true);
        expect(await (await other).text()).toBe("whole");
    });

    it("does so on a broken piece, and on nothing that names no ask", async () => {
        const { app, transport } = await greeted();
        const asked = transport.fetch("/api");
        app.answers(1);
        for (const said of [
            null,
            7,
            { type: "dance", id: 1 },
            { type: "piece", text: "" },
            { type: "failed", id: 9 },
            { type: "answer", id: 9, status: 200, headers: {} },
        ]) {
            app.says(said);
        }
        const text = noted((await asked).text());
        app.says({ type: "piece", id: 1, text: 7, last: true });
        await expect(text).rejects.toBeInstanceOf(TypeError);
    });

    it("is stopped once on broken pieces, and those that still come are taken", async () => {
        const { app, transport } = await greeted();
        const asked = transport.fetch("/api/events");
        app.answers(1);
        app.sends(1, ["kept"]);
        await asked;
        expect(app.toldOf("took")).toEqual([]);
        app.says({ type: "piece", id: 1, text: 7, last: false });
        app.says({ type: "piece", id: 1, text: 7, last: false });
        app.sends(1, ["late", "later"]);
        expect(app.toldOf("stop")).toEqual([{ type: "stop", id: 1 }]);
        expect(app.toldOf("took")).toHaveLength(3);
    });

    it.each([
        ["a head that no answer has", { type: "answer", id: 1, status: 99, headers: {} }],
        ["a head without a status", { type: "answer", id: 1, headers: {} }],
        ["a broken piece", { type: "piece", id: 1, text: 7, last: true }],
    ])("is not stopped on %s if it is a press", async (_, said) => {
        const { app, transport } = await greeted();
        const asked = noted(transport.fetch("/api/call/session_send", PRESS));
        app.says(said);
        await expect(asked).rejects.toBeInstanceOf(TypeError);
        app.sends(1, ["the rest"], true);
        expect(app.toldOf("took")).toHaveLength(1);
        expect(app.toldOf("stop")).toEqual([]);
    });
});

describe("how the app's link stands", () => {
    it("is named as the app names it, and is only being made where it names nothing", async () => {
        const { app, transport } = await greeted();
        const causes = [
            null,
            { up: false, cause: "offline" },
            { up: false, cause: "no-relay" },
            { up: false, cause: "app-too-old" },
            { up: false, cause: "stopped" },
            { up: false, cause: "silent" },
            { up: false, cause: "asleep" },
            { up: false },
            { up: true },
        ].map((standing) => {
            if (standing !== null) {
                app.says({ type: "standing", ...standing });
            }
            return transport.cause?.();
        });
        expect(causes).toEqual([
            "connecting",
            "offline",
            "no-relay",
            "app-too-old",
            "stopped",
            "silent",
            "silent",
            "connecting",
            "connecting",
        ]);
    });

    it("has the link looked at with each change, but not with the first word of it", async () => {
        const { app, transport } = await greeted();
        const doubted = vi.fn();
        const stop = transport.onDoubt?.(doubted);
        app.says({ type: "standing", up: false });
        app.says({ type: "standing", up: false });
        expect(doubted).not.toHaveBeenCalled();
        app.says({ type: "standing", up: true });
        app.says({ type: "standing", up: true });
        expect(doubted).toHaveBeenCalledTimes(1);
        app.says({ type: "standing", up: false, cause: "silent" });
        app.says({ type: "standing", up: false, cause: "offline" });
        expect(doubted).toHaveBeenCalledTimes(3);
        stop?.();
        app.says({ type: "standing", up: true });
        expect(doubted).toHaveBeenCalledTimes(3);
    });

    it("has it looked at as the page comes back into view", async () => {
        const { show, transport } = await greeted();
        const doubted = vi.fn();
        const stop = transport.onDoubt?.(doubted);
        show();
        expect(doubted).toHaveBeenCalledTimes(1);
        stop?.();
        show();
        expect(doubted).toHaveBeenCalledTimes(1);
    });
});

describe("a wish to try now", () => {
    it("is told to every app that goes by a number the page speaks, whatever it offers", async () => {
        const { app, transport } = await greeted();
        transport.tryNow?.();
        transport.tryNow?.();
        expect(app.toldOf("try")).toEqual([{ type: "try" }, { type: "try" }]);
        const other = await greeted({ hello: { ...HELLO, picked: null } });
        other.transport.tryNow?.();
        expect(other.app.toldOf("try")).toEqual([]);
    });
});

describe("the app's own screen", () => {
    const own = async (offers: string[]) => {
        const { app, transport } = await greeted({ hello: { ...HELLO, offers } });
        transport.app?.showOwnScreen();
        return app;
    };

    it("is asked for where the app offers it", async () => {
        const app = await own(["own-screen"]);
        expect(app.toldOf("own-screen")).toEqual([{ type: "own-screen" }]);
    });

    it("is neither asked of an older app, nor told as something a newer one would add", async () => {
        const app = await own([]);
        expect(app.toldOf("own-screen")).toEqual([]);
        expect(added(app).join()).not.toMatch(/screen/i);
        expect((await own(ALL)).toldOf("newer")).toEqual([]);
    });
});

describe("a field for photos", () => {
    const WORDS = ["k3v9", "x0q7"] as const;

    /** A page in an app that offers `offers`, with the fields it opened and the word of each. */
    async function choosing(offers: string[]) {
        const { app, transport } = await greeted({ hello: { ...HELLO, offers } });
        const opens: [string, string | null][] = [];
        const announce = (field: string) =>
            transport.app?.announceChoice((word) => opens.push([field, word]));
        const gives = (word: string) => app.says({ type: "choose", word });
        return { app, opens, announce, gives };
    }

    beforeEach(() => {
        vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"], shouldAdvanceTime: true });
    });
    afterEach(() => vi.useRealTimers());

    it("opens at once with an app that shows no views, which is not told", async () => {
        const { app, opens, announce, gives } = await choosing(["photos", "drafts"]);
        announce("gallery");
        expect(opens).toEqual([["gallery", null]]);
        expect(app.toldOf("choosing")).toEqual([]);
        gives(WORDS[0]);
        expect(opens).toHaveLength(1);
    });

    it("opens with the word the app gives, and once", async () => {
        const { app, opens, announce, gives } = await choosing(["photos", "views"]);
        gives("early");
        announce("gallery");
        expect(app.toldOf("choosing")).toEqual([{ type: "choosing" }]);
        expect(opens).toEqual([]);
        gives(WORDS[0]);
        gives(WORDS[1]);
        vi.advanceTimersByTime(2 * CHOOSE_WITHIN);
        expect(opens).toEqual([["gallery", WORDS[0]]]);
    });

    it("opens without a word where the app gives none for a second, and not again", async () => {
        const { opens, announce, gives } = await choosing(["photos", "views"]);
        announce("gallery");
        vi.advanceTimersByTime(CHOOSE_WITHIN - 100);
        expect(opens).toEqual([]);
        vi.advanceTimersByTime(100);
        expect(opens).toEqual([["gallery", null]]);
        gives(WORDS[0]);
        expect(opens).toHaveLength(1);
    });

    it("gives way to the next, which has its own second and its own word", async () => {
        const { app, opens, announce, gives } = await choosing(["photos", "views"]);
        announce("gallery");
        vi.advanceTimersByTime(CHOOSE_WITHIN - 100);
        announce("camera");
        expect(app.toldOf("choosing")).toHaveLength(2);
        vi.advanceTimersByTime(200);
        gives(WORDS[0]);
        expect(opens).toEqual([]);
        gives(WORDS[1]);
        expect(opens).toEqual([["camera", WORDS[1]]]);
    });

    it("takes no word that comes late for that of the next press", async () => {
        const { opens, announce, gives } = await choosing(["photos", "views"]);
        announce("gallery");
        vi.advanceTimersByTime(CHOOSE_WITHIN);
        announce("camera");
        gives(WORDS[0]);
        gives(WORDS[1]);
        expect(opens).toEqual([
            ["gallery", null],
            ["camera", WORDS[1]],
        ]);
    });
});

describe("a view that did not come into its frame", () => {
    it("is told by its id to all who listen", async () => {
        const { app, transport } = await greeted();
        const [one, other] = [vi.fn(), vi.fn()];
        const stop = transport.app?.onViewFailed(one);
        transport.app?.onViewFailed(other);
        app.says({ type: "view-failed", view: FINGERPRINT });
        stop?.();
        app.says({ type: "view-failed", view: "00" });
        app.says({ type: "view-failed" });
        expect(one.mock.calls).toEqual([[FINGERPRINT]]);
        expect(other.mock.calls).toEqual([[FINGERPRINT], ["00"]]);
    });
});

describe("the sessions that wait", () => {
    const waiting = async (offers: string[]) => {
        const { app, transport } = await greeted({ hello: { ...HELLO, offers } });
        transport.app?.waiting([12, 15]);
        transport.app?.waiting([]);
        return app.toldOf("waiting");
    };

    it("are told to an app that shows notices, also that there are none", async () => {
        expect(await waiting(["notices"])).toEqual([
            { type: "waiting", sessions: [12, 15] },
            { type: "waiting", sessions: [] },
        ]);
    });

    it("are never told to any other", async () => {
        expect(await waiting(["photos", "drafts", "views"])).toEqual([]);
    });
});

describe("a notice that was pressed", () => {
    const pressed = (session: number) => ({ type: "open", session });

    it("is told to all who listen, each time", async () => {
        const { app, transport } = await greeted();
        const [one, other] = [vi.fn(), vi.fn()];
        const stop = transport.app?.onOpen(one);
        transport.app?.onOpen(other);
        app.says(pressed(12));
        stop?.();
        app.says(pressed(12));
        app.says(pressed(0));
        expect(one.mock.calls).toEqual([[12]]);
        expect(other.mock.calls).toEqual([[12], [12]]);
    });

    it("is kept while nobody listens, the last one alone, and then told once", async () => {
        const { app, transport } = inApp({ hello: null });
        app.says(HELLO);
        app.says(pressed(12));
        app.says(pressed(15));
        const [first, second] = [vi.fn(), vi.fn()];
        transport.app?.onOpen(first)();
        transport.app?.onOpen(second);
        expect(first.mock.calls).toEqual([[15]]);
        expect(second).not.toHaveBeenCalled();
    });
});

describe("what other apps shared", () => {
    const SHARES = { hello: { ...HELLO, offers: ["share"] } };
    const WAITS = { type: "share", share: 3, text: true, images: 2, again: false };
    const SHARE_3 = { id: 3, hasText: true, images: 2, again: false };
    const CONTENT = { type: "share-content", share: 3, text: "roses", images: ["/share/a1"] };

    /** The page's end of an app that takes in what others share, and all it is asked for. */
    async function sharing(script: Script = SHARES) {
        const one = await greeted(script);
        const shares = one.transport.app?.shares;
        if (shares === undefined) {
            throw new Error("the page is in no app");
        }
        const said = () => one.app.told.filter(({ type }) => type.startsWith("share-"));
        return { ...one, shares, said };
    }

    it("is something the page says it knows, before it says that it is drawn", async () => {
        const { app, transport } = inApp({ hello: null });
        transport.app?.layers(1);
        app.says({ ...HELLO, offers: ["share"] });
        expect(app.told.map(({ type }) => type)).toEqual(["hello", "newer", "shares", "layers"]);
    });

    it("is not spoken of to an app that takes none in", async () => {
        const { app } = await greeted({ hello: { ...HELLO, offers: ALL.slice(0, 4) } });
        expect(app.toldOf("shares")).toEqual([]);
    });

    it("is told once somebody listens, and until it was answered", async () => {
        const { app, shares } = await sharing();
        app.says(WAITS);
        const first = vi.fn();
        shares.onShare(first)();
        const second = vi.fn();
        shares.onShare(second);
        expect([first.mock.calls, second.mock.calls]).toEqual([[[SHARE_3]], [[SHARE_3]]]);
        shares.later(3);
        const third = vi.fn();
        shares.onShare(third);
        expect(third).not.toHaveBeenCalled();
        app.says({ ...WAITS, again: true });
        expect(third).toHaveBeenCalledExactlyOnceWith({ ...SHARE_3, again: true });
        expect(first).toHaveBeenCalledOnce();
    });

    it("is gone for all who listen, but not for another that is", async () => {
        const { app, shares } = await sharing();
        const heard = vi.fn();
        shares.onShare(heard);
        app.says(WAITS);
        app.says({ type: "share-gone", share: 2 });
        expect(heard.mock.calls).toEqual([[SHARE_3]]);
        app.says({ type: "share-gone", share: 3 });
        expect(heard.mock.calls).toEqual([[SHARE_3], [null]]);
    });

    it("is given to whoever takes it", async () => {
        const { app, shares, said } = await sharing();
        app.says(WAITS);
        const taken = shares.take(3);
        expect(said()).toEqual([{ type: "share-take", share: 3 }]);
        app.says({ ...CONTENT, share: 2 });
        app.says(CONTENT);
        expect(await taken).toEqual({ text: "roses", images: ["/share/a1"] });
    });

    it("is nothing to who takes it as it goes, or puts it off, or takes it twice", async () => {
        const { app, shares, said } = await sharing();
        app.says(WAITS);
        const gone = shares.take(3);
        app.says({ type: "share-gone", share: 3 });
        expect(await gone).toBeNull();
        const off = shares.take(3);
        shares.later(3);
        expect(await off).toBeNull();
        const [first, second] = [shares.take(3), shares.take(3)];
        expect(await first).toBeNull();
        app.says(CONTENT);
        expect(await second).toMatchObject({ text: "roses" });
        expect(said().map(({ type }) => type)).toEqual([
            "share-take",
            "share-take",
            "share-later",
            "share-take",
            "share-take",
        ]);
    });

    it("has images at the app's own door, one of which may be one nobody can read", async () => {
        const { doors, shares } = await sharing();
        doors.set("/share/a1", () => new Response("a JPEG"));
        doors.set("/share/b2", () => new Response(null, { status: 422 }));
        expect(await (await shares.image("/share/a1"))?.text()).toBe("a JPEG");
        expect(await shares.image("/share/b2")).toBeNull();
        await expect(shares.image("/share/c3")).rejects.toBeInstanceOf(Error);
    });

    it("ends with what became of it", async () => {
        const { shares, said } = await sharing();
        shares.placed(3);
        shares.dropped(4);
        shares.later(5);
        expect(said()).toEqual([
            { type: "share-placed", share: 3 },
            { type: "share-dropped", share: 4 },
            { type: "share-later", share: 5 },
        ]);
    });
});

describe("a newer UI", () => {
    const newer = { type: "ui", fingerprint: FINGERPRINT };

    it("is told once, and never of the page's own", async () => {
        const { app, transport } = await greeted();
        const told = vi.fn();
        transport.onUiChanged?.(told);
        app.says({ type: "ui", fingerprint: HELLO.ui });
        expect(told).not.toHaveBeenCalled();
        app.says(newer);
        app.says(newer);
        app.says({ type: "ui", fingerprint: "cc".repeat(32) });
        expect(told).toHaveBeenCalledTimes(1);
    });

    it("is kept for who listens later, and told to nobody who stopped", async () => {
        const { app, transport } = await greeted();
        const stopped = vi.fn();
        transport.onUiChanged?.(stopped)();
        app.says(newer);
        const told = vi.fn();
        transport.onUiChanged?.(told);
        expect(told).toHaveBeenCalledTimes(1);
        expect(stopped).not.toHaveBeenCalled();
    });

    it("counts too where the app named it before its first word", async () => {
        const { app, transport } = inApp({ hello: null });
        const told = vi.fn();
        transport.onUiChanged?.(told);
        app.says(newer);
        expect(told).not.toHaveBeenCalled();
        app.says(HELLO);
        expect(told).toHaveBeenCalledTimes(1);
    });

    it("is none where the app does not say which the page has, as that would go round", async () => {
        const { app, transport } = await greeted({ hello: { ...HELLO, ui: null } });
        const told = vi.fn();
        transport.onUiChanged?.(told);
        app.says(newer);
        expect(told).not.toHaveBeenCalled();
    });
});

describe("what the app is beside the link", () => {
    it("is known from its first word on, and told then", async () => {
        const { app, transport } = inApp({ hello: null });
        const phone = transport.app;
        const said = vi.fn(() => phone?.host()?.name);
        phone?.onSaid(said);
        phone?.onSaid(vi.fn())();
        expect(phone?.said()).toBe(false);
        expect(phone?.host()).toBeNull();
        expect(phone?.offers("photos")).toBe(false);
        app.says({ ...HELLO, offers: ["photos"] });
        expect(said).toHaveReturnedWith("Studio");
        expect(phone?.said()).toBe(true);
        expect(phone?.offers("photos")).toBe(true);
        expect(phone?.offers("views")).toBe(false);
        expect(phone?.host()).toBe(phone?.host());
    });

    it.each([
        [["views"], ["Photos in a message", BRINGS, NOTICES, SHARE]],
        [["photos"], [VIEWS, BRINGS, NOTICES, SHARE]],
        [
            ["photos", "drafts"],
            [VIEWS, NOTICES, SHARE],
        ],
        [
            ["photos", "drafts", "views"],
            [NOTICES, SHARE],
        ],
        [["photos", "drafts", "views", "notices"], [SHARE]],
        [[...ALL, "wings"], []],
    ])("with %j to offer is told what a newer one would bring", async (offers, newer) => {
        const { app } = await greeted({ hello: { ...HELLO, offers } });
        expect(added(app)).toEqual(newer);
    });

    it("hears of every change of the layers, and hands on each Back", async () => {
        const { app, transport } = await greeted();
        const back = vi.fn();
        const stop = transport.app?.onBack(back);
        expect(app.toldOf("layers")).toEqual([]);
        transport.app?.layers(1);
        transport.app?.layers(1);
        transport.app?.layers(0);
        expect(app.toldOf("layers").map(({ open }) => open)).toEqual([1, 1, 0]);
        app.says({ type: "back" });
        app.says({ type: "back" });
        expect(back).toHaveBeenCalledTimes(2);
        stop?.();
        app.says({ type: "back" });
        expect(back).toHaveBeenCalledTimes(2);
    });

    it("opens a link as the page does", async () => {
        const { opened, transport } = await greeted();
        transport.open?.("https://example.com/");
        expect(opened).toEqual(["https://example.com/"]);
    });
});

describe("pageAround", () => {
    afterEach(() => vi.unstubAllGlobals());

    it("says that the page is back in view, and not that it goes", () => {
        const page = Object.assign(new EventTarget(), { visibilityState: "hidden" });
        vi.stubGlobal("window", { location: { hostname: "app.swarmed.invalid" } });
        vi.stubGlobal("document", page);
        const shown = vi.fn();
        const stop = pageAround().onShown(shown);
        const turns = (state: string) => {
            page.visibilityState = state;
            page.dispatchEvent(new Event("visibilitychange"));
        };
        turns("hidden");
        expect(shown).not.toHaveBeenCalled();
        turns("visible");
        expect(shown).toHaveBeenCalledTimes(1);
        stop();
        turns("visible");
        expect(shown).toHaveBeenCalledTimes(1);
    });
});

describe("appPort", () => {
    afterEach(() => vi.unstubAllGlobals());

    it("is the object the app put into the page", () => {
        const port = { postMessage: vi.fn(), onmessage: null };
        vi.stubGlobal("swarmedApp", port);
        expect(appPort()).toBe(port);
    });

    it.each([undefined, null, "app", {}, { postMessage: "no" }])("is none for %j", (port) => {
        vi.stubGlobal("swarmedApp", port);
        expect(appPort()).toBeNull();
    });
});
