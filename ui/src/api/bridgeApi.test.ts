import { afterEach, describe, expect, it, vi } from "vitest";
import { type Asked, HELLO, type Served, TestApp, testPage } from "../testApp";
import { bridgeTransport } from "./bridge";
import { AnswerGone, AnswerLost, NotSent, ON_THE_MAC, type RemoteLink } from "./client";
import { createHttpApi, type Transport } from "./http";

// The page in the phone app as the UI has it: the real `Api` over the real bridge, with a scripted
// app and the host behind that.

const LISTING = {
    version: "0.9.0",
    commands: [
        { name: "overview", ordered: false },
        { name: "session_send", ordered: false },
        { name: "session_allow", ordered: true },
        { name: "session_interrupt", ordered: true },
    ],
    run: "9900".repeat(4),
    ui: HELLO.ui,
};

/** What the host answers, by the path without `/api/`; `undefined` leaves an ask open. */
type Host = Record<string, Served | undefined>;

const ends: AbortController[] = [];

afterEach(() => {
    for (const end of ends.splice(0)) {
        end.abort();
    }
    vi.useRealTimers();
    vi.unstubAllGlobals();
});

/** A page in the app before a host, which serves the listing, its events and what `host` says. */
function opened(
    host: Host = {},
    more: Partial<Transport> = {},
    hello: typeof HELLO | null = HELLO,
) {
    const serve = (asked: Asked): Served | undefined => {
        const name = asked.path.replace(/^\/api\/?(call\/)?/, "");
        if (name in host) {
            return host[name];
        }
        if (name === "events") {
            queueMicrotask(() => app.answers(asked.id));
            return undefined;
        }
        return { body: name === "" ? LISTING : null };
    };
    const app = new TestApp({ serve, hello });
    const { page, show } = testPage();
    const end = new AbortController();
    ends.push(end);
    const transport = bridgeTransport(app, page);
    const api = createHttpApi({ ...transport, retryIn: () => 5, signal: end.signal, ...more });
    if (!api.remote) {
        throw new Error("a page in the app has a link");
    }
    return { api, app, host, show, remote: api.remote };
}

/** The same once it is linked to the events, which `tells` writes into. */
async function linked(...how: Parameters<typeof opened>) {
    const one = opened(...how);
    const links = vi.fn();
    await one.api.onEventsLagged(links);
    await vi.waitFor(() => expect(links).toHaveBeenCalled());
    const tells = (...texts: string[]) => {
        one.app.sends(one.app.askedFor("/api/events").at(-1)?.id ?? 0, texts);
    };
    return { ...one, links, tells };
}

/** Long enough for anything sent by itself to have gone out. */
const later = () => new Promise((done) => setTimeout(done, 60));

describe("agents' documents in the phone app", () => {
    const AT = "https://views.swarmed.invalid";
    const ID = "0123456789abcdef0123456789abcdef";
    const named = ["view_put", "app_put"].map((name) => ({ name, ordered: true }));
    const commands = [...LISTING.commands, ...named];
    const host = (more: object): Host => ({
        "": { body: { ...LISTING, commands, ...more } },
        view_put: { body: ID },
        app_put: { body: { id: ID, policy: "", reaches: [], refused: [] } },
    });
    const csp = { connect: [], resources: [], frames: [], base_uris: [] };

    it("load from the address that the host names, each by its id", async () => {
        const { api, remote } = opened(host({ views: null, views_address: AT }));
        await remote.connect();
        expect(remote.offers("view_put")).toBe(true);
        expect(remote.offers("app_put")).toBe(true);
        expect(await api.viewUrl("<p>hi</p>")).toBe(`${AT}/${ID}`);
        expect((await api.appUrl(3, "toolu_1", "<html></html>", csp)).address).toBe(`${AT}/${ID}`);
    });

    it.each([{}, { views_address: null }, { views_address: "" }, { views_address: 24_288 }])(
        "are the Mac's where the host names no address: %j",
        async (more) => {
            const { api, remote } = opened(host({ views: null, ...more }));
            await remote.connect();
            expect(remote.offers("view_put")).toBe(false);
            expect(remote.offers("app_put")).toBe(false);
            await expect(api.viewUrl("<p>hi</p>")).rejects.toBe(ON_THE_MAC);
        },
    );
});

describe("a page in the phone app", () => {
    it("is paired from the start, and reads what the host serves", async () => {
        const { api, app, remote } = opened();
        expect(remote.paired()).toBe(true);
        await remote.connect();
        expect(remote.offers("session_send")).toBe(true);
        expect(remote.offers("terminal_open")).toBe(false);
        expect(await api.version()).toBe("0.9.0");
        expect(remote.app?.host()).toEqual({ name: "Studio", colour: "blue" });
        expect(app.askedFor("/api")).toHaveLength(1);
    });

    it("hears the host's events, one whose line comes in two pieces once and whole", async () => {
        const { api, tells } = await linked();
        const heard = vi.fn();
        await api.onSessionEvent(heard);
        const event = {
            session_id: 12,
            event: { type: "text", text: "The roses are watered. 🌹" },
        };
        const line = `${JSON.stringify({ session: event })}\n`;
        tells(`{"ping":1}\n${line}`, line.slice(0, 40), line.slice(40));
        await vi.waitFor(() => expect(heard).toHaveBeenCalledTimes(2));
        await later();
        expect(heard.mock.calls).toEqual([[event], [event]]);
    });

    it("answers a request, and sends a message, each as a press", async () => {
        const { api, app } = await linked();
        await api.sessionAllow(12, "req_1");
        await api.sessionSend(12, "Please water the roses 🌹");
        const [allowed, sent] = [
            app.askedFor("/api/call/session_allow"),
            app.askedFor("/api/call/session_send"),
        ];
        expect(allowed.map(({ body }) => JSON.parse(body))).toEqual([
            { id: 12, requestId: "req_1" },
        ]);
        expect(sent.map(({ body }) => JSON.parse(body))).toMatchObject([
            { id: 12, text: "Please water the roses 🌹" },
        ]);
        const names = [...allowed, ...sent].map(({ headers }) => headers);
        for (const headers of names) {
            expect(headers["swarmed-press"]).toMatch(/^[0-9a-f]{32}$/);
            expect(headers["swarmed-run"]).toBe(LISTING.run);
        }
        expect(names[0]?.["swarmed-press"]).not.toBe(names[1]?.["swarmed-press"]);
    });

    it("has no token anywhere, and leaves the browser's storage alone", async () => {
        const touched = vi.fn();
        const storage = new Proxy({}, { get: touched, set: touched, has: touched });
        vi.stubGlobal("localStorage", storage);
        vi.stubGlobal("sessionStorage", storage);
        const { api, app, remote } = await linked({ session_interrupt: { status: 401, body: {} } });
        await api.overview();
        await api.sessionSend(12, "hello");
        await api.sessionInterrupt(12).catch(() => undefined);
        await remote.settled();
        const named = new Set(app.asked.flatMap(({ headers }) => Object.keys(headers)));
        expect([...named].sort()).toEqual(["content-type", "swarmed-press", "swarmed-run"]);
        expect(JSON.stringify(app.told)).not.toMatch(/authorization|bearer/i);
        expect(touched).not.toHaveBeenCalled();
    });

    it("takes a 401 for a refusal like any other, and is never told to pair again", async () => {
        const refused = { status: 401, body: { error: "The host said no." } };
        const { api, app, host, remote } = await linked({ session_send: refused });
        const paired = vi.fn();
        remote.onPaired(paired);
        await expect(api.sessionSend(12, "hello")).rejects.toBe("The host said no.");
        expect(remote.paired()).toBe(true);
        // Not even to its events, which it goes on asking for.
        host.events = refused;
        const before = app.askedFor("/api/events");
        app.says({ type: "failed", id: before.at(-1)?.id });
        await vi.waitFor(() =>
            expect(app.askedFor("/api/events").length).toBeGreaterThan(before.length + 1),
        );
        expect(remote.paired()).toBe(true);
        expect(paired).not.toHaveBeenCalled();
    });

    it("refuses to be paired, asking nobody", async () => {
        const { app, remote } = await linked();
        const asked = app.asked.length;
        await expect(remote.pair("1234-5678", "Phone")).rejects.toMatch("paired");
        expect(app.asked).toHaveLength(asked);
    });

    it("waits for a host that does not answer at once before it counts as settled", async () => {
        const { app, host, remote } = await linked();
        host[""] = "failed";
        const settled = vi.fn();
        void remote.settled().then(settled);
        const before = app.askedFor("/api").length;
        await vi.waitFor(() => expect(app.askedFor("/api").length).toBeGreaterThan(before + 1));
        expect(settled).not.toHaveBeenCalled();
        delete host[""];
        await vi.waitFor(() => expect(settled).toHaveBeenCalled());
    });

    it("is offline where the app says so, once the host is out of reach", async () => {
        const { app, host, remote } = await linked();
        app.says({ type: "standing", up: true });
        host[""] = "failed";
        host.events = "failed";
        app.says({ type: "failed", id: app.askedFor("/api/events").at(-1)?.id });
        app.says({ type: "standing", up: false, cause: "offline" });
        await vi.waitFor(() =>
            expect(remote.standing()).toMatchObject({ up: false, kind: "offline" }),
        );
        delete host[""];
        delete host.events;
        app.says({ type: "standing", up: true });
        await vi.waitFor(() => expect(remote.standing()).toEqual({ up: true }));
    });
});

describe("a link that the app has just lost", () => {
    /** What the page's link is from the first moment on, each time that changes. */
    async function lost(...standings: object[]) {
        const { app, host, remote } = await linked();
        app.says({ type: "standing", up: true });
        const kinds: string[] = [];
        remote.onStanding(() => {
            const now = remote.standing();
            const kind = now.up ? "up" : now.kind;
            if (kinds.at(-1) !== kind) {
                kinds.push(kind);
            }
        });
        // Asks wait for a link in the app, as the host's events do.
        host[""] = undefined;
        for (const standing of standings) {
            app.says({ type: "standing", up: false, ...standing });
            await later();
        }
        delete host[""];
        app.says({ type: "standing", up: true });
        await vi.waitFor(() => expect(remote.standing()).toEqual({ up: true }));
        return kinds;
    }

    it("is only being made, until the app says more, and never reads as no answer", async () => {
        expect(await lost({})).toEqual(["connecting", "up"]);
        expect(await lost({ cause: "offline" }, {})).toEqual(["offline", "connecting", "up"]);
        expect(await lost({}, { cause: "no-relay" })).toEqual([
            "connecting",
            "no-relay",
            "connecting",
            "up",
        ]);
    });
});

describe("Try again in the phone app", () => {
    it("is told to the app with each press while the link is down, and never by itself", async () => {
        const { app, host, remote, show } = await linked();
        app.says({ type: "standing", up: true });
        remote.retry();
        expect(app.toldOf("try")).toEqual([]);
        // Asks wait for a link in the app, and the page asks for the events by itself.
        host[""] = undefined;
        host.events = undefined;
        app.says({ type: "standing", up: false });
        show();
        app.says({ type: "standing", up: false, cause: "stopped" });
        await later();
        expect(remote.standing()).toMatchObject({ up: false, kind: "stopped" });
        expect(app.toldOf("try")).toEqual([]);
        const asked = app.askedFor("/api/events").length;
        remote.retry();
        remote.retry();
        await later();
        expect(app.toldOf("try")).toHaveLength(2);
        // The page's own try is young, and goes on.
        expect(app.askedFor("/api/events")).toHaveLength(asked);
        delete host[""];
        delete host.events;
        app.says({ type: "standing", up: true });
        await vi.waitFor(() => expect(remote.standing()).toEqual({ up: true }));
        remote.retry();
        expect(app.toldOf("try")).toHaveLength(2);
    });
});

describe("a press in the phone app", () => {
    const SENT = "/api/call/session_send";

    /** What a message sent comes to, where the app answers it with `served`. */
    async function sending(served: Served, more: Host = {}) {
        const one = await linked({ session_send: served, ...more });
        const came = await one.api.sessionSend(12, "hello").catch((why: unknown) => why);
        return { ...one, came };
    }

    it("is done as the host answers it", async () => {
        const { app, came } = await sending({ body: { queued: 3 } });
        expect(came).toEqual({ queued: 3 });
        await later();
        expect(app.askedFor(SENT)).toHaveLength(1);
        expect(app.askedFor("/api/press")).toEqual([]);
    });

    it.each<[string, Served, unknown]>([
        [
            "not sent where it was not done",
            { status: 409, body: { error: "", press: "void" } },
            NotSent,
        ],
        [
            "got where its answer is gone",
            { status: 409, body: { error: "", press: "answer_gone" } },
            AnswerGone,
        ],
        ["lost where nobody knows", "failed", AnswerLost],
    ])("is %s, and goes out once", async (_, served, kind) => {
        const { app, came } = await sending(served);
        expect(came).toBeInstanceOf(kind);
        await later();
        expect(app.askedFor(SENT)).toHaveLength(1);
        expect(app.askedFor("/api/press")).toEqual([]);
        expect(app.toldOf("stop")).toEqual([]);
    });

    it("can be asked after later, by its name, and is not sent again for that", async () => {
        const done = { body: { press: "done", status: 200, answer: { queued: 1 } } };
        const { app, came } = await sending("failed", { press: done });
        expect(await (came as AnswerLost).ask?.()).toEqual({ queued: 1 });
        const [sent, question] = [app.askedFor(SENT), app.askedFor("/api/press")];
        expect(sent).toHaveLength(1);
        expect(question).toHaveLength(1);
        expect(question[0]).toMatchObject({ method: "POST", body: "" });
        expect(question[0]?.headers["swarmed-press"]).toBe(sent[0]?.headers["swarmed-press"]);
    });

    it("says its name before it goes out, by which a later page can ask what came of it", async () => {
        const done = { body: { press: "done", status: 200, answer: { queued: 1 } } };
        const { api, app, remote } = await linked({ session_send: { body: null }, press: done });
        const told = vi.fn(() => expect(app.askedFor(SENT)).toEqual([]));
        const call = api.sessionSend(12, "hello");
        remote.whenNamed(call, told);
        await call;
        const key = app.askedFor(SENT)[0]?.headers["swarmed-press"] ?? "";
        const press = { command: "session_send", key, run: LISTING.run };
        expect(told.mock.calls).toEqual([[press]]);
        const late = vi.fn();
        remote.whenNamed(call, late);
        expect(late).toHaveBeenCalledWith(press);
        const next = await linked({ press: done });
        expect(await next.remote.askAfter(press)).toEqual({ queued: 1 });
        const [question] = next.app.askedFor("/api/press");
        expect(question?.headers).toMatchObject({
            "swarmed-press": key,
            "swarmed-run": LISTING.run,
        });
        expect(next.app.askedFor(SENT)).toEqual([]);
    });

    it.each([
        ["did not get", { press: "not_done" }, NotSent],
        ["got, and forgot what came of it", { press: "answer_gone" }, AnswerGone],
        ["is another run by now, which cannot say it", { press: "another_run" }, AnswerLost],
    ])("asked after by a later page, is one that the host %s", async (_, body, kind) => {
        const { remote } = await linked({ press: { body } });
        const press = { command: "session_send", key: "0".repeat(32), run: LISTING.run };
        const came = await remote.askAfter(press).catch((error: unknown) => error);
        expect(came).toBeInstanceOf(kind);
    });

    it("is left to the app as the link proves dead, and answered once it knows", async () => {
        const limits = { attempt: 30, answer: 20, askAgain: 5, foundOut: 5000 };
        const { api, app, host, remote } = await linked({ session_send: undefined }, { limits });
        const call = api.sessionSend(12, "hello");
        const sought = vi.fn();
        remote.whenSought(call, sought);
        await vi.waitFor(() => expect(app.askedFor(SENT)).toHaveLength(1));
        // The host is silent, and the app ends the events.
        host[""] = undefined;
        host.events = undefined;
        app.says({ type: "failed", id: app.askedFor("/api/events").at(-1)?.id });
        await vi.waitFor(() => expect(sought).toHaveBeenCalled());
        const id = app.askedFor(SENT)[0]?.id ?? 0;
        expect(app.toldOf("stop").map((stop) => stop.id)).not.toContain(id);
        app.answers(id);
        app.sends(id, ["null"], true);
        await expect(call).resolves.toBeNull();
        expect(app.askedFor(SENT)).toHaveLength(1);
    });
});

describe("a newer UI of the host's, to a page the app kept", () => {
    const newer = { type: "ui", fingerprint: "bb".repeat(32) };

    function watched(remote: RemoteLink) {
        const told = vi.fn();
        remote.onUiChanged(told);
        return told;
    }

    it("is what the app says, once", async () => {
        const { app, remote } = await linked();
        const told = watched(remote);
        app.says(newer);
        app.says(newer);
        expect(told).toHaveBeenCalledTimes(1);
    });

    it("is not lost on who listens only then, nor if it came before all else", async () => {
        const late = await linked();
        late.app.says(newer);
        expect(watched(late.remote)).toHaveBeenCalledTimes(1);
        const early = opened({}, {}, null);
        early.app.says(newer);
        const told = watched(early.remote);
        expect(told).not.toHaveBeenCalled();
        early.app.says(HELLO);
        expect(told).toHaveBeenCalledTimes(1);
    });

    it("is heard in the background, where no timer of the page's runs", async () => {
        vi.useFakeTimers();
        const { app, remote } = opened();
        const told = watched(remote);
        await vi.advanceTimersByTimeAsync(100);
        // From here on no timer moves.
        app.says(newer);
        expect(told).toHaveBeenCalledTimes(1);
        expect(watched(remote)).toHaveBeenCalledTimes(1);
    });

    it("is none for all the listing says, first or later", async () => {
        const host: Host = { "": { body: { ...LISTING, ui: newer.fingerprint } } };
        const { app, links, remote } = await linked(host);
        const told = watched(remote);
        host[""] = { body: { ...LISTING, ui: "cc".repeat(32) } };
        app.says({ type: "failed", id: app.askedFor("/api/events").at(-1)?.id });
        await vi.waitFor(() => expect(links).toHaveBeenCalledTimes(2));
        await remote.connect();
        expect(told).not.toHaveBeenCalled();
    });
});

describe("the api of a page", () => {
    /** `index.ts` as a page loads it, with `port` as what the phone app put into it. */
    async function loaded(port: TestApp | undefined) {
        vi.resetModules();
        vi.stubGlobal("swarmedApp", port);
        vi.stubGlobal("window", { location: { hostname: "app.swarmed.invalid", search: "" } });
        vi.stubGlobal("document", new EventTarget());
        return (await import("./index")).api;
    }

    it("is the bridge's where the phone app put its object into the page, and else is not", async () => {
        const app = new TestApp({ hello: null });
        const api = await loaded(app);
        expect(app.told).toEqual([{ type: "hello", speaks: [1] }]);
        expect(api.remote?.app).toBeDefined();
        expect((await loaded(undefined)).remote?.app).toBeUndefined();
    });
});
