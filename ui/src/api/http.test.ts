import { afterEach, describe, expect, it, vi } from "vitest";
import { type Api, ON_THE_MAC } from "./client";
import {
    CallsUnderWay,
    createHttpApi,
    openHere,
    overLimit,
    TOKEN_KEY,
    type Transport,
    takeLines,
    tooLargeSaid,
    viewsAddress,
} from "./http";
import type { SessionEvent } from "./types";

/** A browser's storage, in memory. */
class MemoryStorage {
    readonly kept = new Map<string, string>();
    getItem(key: string) {
        return this.kept.get(key) ?? null;
    }
    setItem(key: string, value: string) {
        this.kept.set(key, value);
    }
    removeItem(key: string) {
        this.kept.delete(key);
    }
}

/** One request the fake Mac was asked. */
interface Asked {
    url: string;
    init: RequestInit | undefined;
}

/** What the fake Mac serves: `overview` as it comes, sending in order. */
const LISTING = {
    version: "0.9.0",
    commands: [
        { name: "overview", ordered: false },
        { name: "session_events", ordered: false },
        { name: "session_send", ordered: true },
        { name: "session_interrupt", ordered: true },
    ],
};

function json(body: unknown, status = 200): Response {
    return new Response(JSON.stringify(body), {
        status,
        headers: { "Content-Type": "application/json" },
    });
}

/** An event stream the test writes into, which fails as a real one does once its request is aborted. */
function eventStream(init: RequestInit | undefined) {
    let writer: ReadableStreamDefaultController<Uint8Array> | null = null;
    const body = new ReadableStream<Uint8Array>({
        start(controller) {
            writer = controller;
        },
    });
    init?.signal?.addEventListener("abort", () => writer?.error(new Error("aborted")));
    const encoder = new TextEncoder();
    return {
        response: new Response(body, { headers: { "Content-Type": "application/x-ndjson" } }),
        write: (text: string) => writer?.enqueue(encoder.encode(text)),
        end: () => writer?.close(),
    };
}

type Answer = (url: string, init: RequestInit | undefined) => Response | Promise<Response>;

/** Every test's link, ended after it so that no stream is followed on. */
const ends: AbortController[] = [];

afterEach(() => {
    for (const end of ends.splice(0)) {
        end.abort();
    }
    vi.useRealTimers();
});

/** A window elsewhere over a fake Mac answering with `answer`, holding `token` if given. */
function elsewhere(answer: Answer, token: string | null = "t0k", more: Partial<Transport> = {}) {
    const asked: Asked[] = [];
    const storage = new MemoryStorage();
    if (token !== null) {
        storage.setItem(TOKEN_KEY, token);
    }
    const end = new AbortController();
    ends.push(end);
    const api = createHttpApi({
        fetch: async (url, init) => {
            asked.push({ url, init });
            return answer(url, init);
        },
        storage,
        hostname: "100.101.12.34",
        retryIn: () => 0,
        signal: end.signal,
        ...more,
    });
    return { api, asked, storage };
}

/** The fake Mac's answer to `GET /api`, and `then` for anything else. */
function serving(then: Answer): Answer {
    return (url, init) => (url === "/api" ? json(LISTING) : then(url, init));
}

/** The listing with terminals among the commands, as while `remote_shell` is on. */
const WITH_SHELL = {
    ...LISTING,
    commands: [...LISTING.commands, { name: "terminal_open", ordered: true }],
};

/** What a Mac whose offers change answers its listing with: `now`, or a refusal with a status. */
interface Listed {
    now: unknown;
    refused: number | null;
}

/**
 * A Mac whose listing is what `listed` holds when read; a call answers as a terminal opened
 * does, and each link to its events is a stream of its own, kept in `streams`.
 */
function changing(listed: Listed) {
    const streams: ReturnType<typeof eventStream>[] = [];
    const answer: Answer = (url, init) => {
        if (url === "/api") {
            const { now, refused } = listed;
            return refused === null ? json(now) : json({ error: "busy" }, refused);
        }
        if (url !== "/api/events") {
            return json({ replay: "", end: 0, run: 0, ended: false });
        }
        const stream = eventStream(init);
        streams.push(stream);
        return stream.response;
    };
    return { answer, streams };
}

/** Long enough for `settled()` to have resolved, were nothing in its way. */
const longer = () => new Promise((done) => setTimeout(done, 250));

/**
 * A page linked to a Mac whose `GET /api` is answered from then on with what `ask` gives, or
 * its listing for `null`. A message sent is answered once the test calls what `held` holds,
 * and a stop is refused as by a Mac that no longer knows the browser. A question that failed is
 * asked again after `pause`; `linkAgain` has the next link made at once.
 */
async function settling(
    ask: () => Response | Promise<Response> | null,
    pause: (attempt: number) => number = () => 60_000,
) {
    const { answer, streams } = changing({ now: LISTING, refused: null });
    const held: (() => void)[] = [];
    let linked = false;
    let linking = false;
    const retryIn = (attempt: number) => {
        const now = linking;
        linking = false;
        return now ? 0 : pause(attempt);
    };
    const mac: Answer = (url, init) => {
        if (url === "/api" && linked) {
            return hanging(init, ask() ?? json(LISTING));
        }
        if (url === "/api/call/session_send") {
            return new Promise((done) => held.push(() => done(json(null))));
        }
        if (url === "/api/call/session_interrupt") {
            return json({ error: "revoked" }, 401);
        }
        return answer(url, init);
    };
    const { api, asked } = elsewhere(mac, "t0k", { retryIn });
    const links = vi.fn();
    await api.onEventsLagged(links);
    await vi.waitFor(() => expect(links).toHaveBeenCalledTimes(1));
    linked = true;
    const settled = vi.fn();
    const start = () => void api.remote?.settled().then(settled);
    const linkAgain = () => {
        linking = true;
        streams.at(-1)?.end();
    };
    /** The questions whether the Mac answers, apart from the listing each link reads first. */
    const questions = () =>
        asked.filter(({ url }, at) => url === "/api" && asked[at - 1]?.url !== "/api/events");
    return { api, held, links, questions, settled, start, linkAgain };
}

/** `answer`, or a failure as a real `fetch` has once its request is given up. */
function hanging(init: RequestInit | undefined, answer: Response | Promise<Response>) {
    const gone = new Promise<Response>((_, fail) => {
        init?.signal?.addEventListener("abort", () => fail(new Error("aborted")));
    });
    return Promise.race([answer, gone]);
}

function header(init: RequestInit | undefined, name: string): string | undefined {
    return (init?.headers as Record<string, string> | undefined)?.[name];
}

/** What a Mac serves that shows agents' documents, from port 24288, and images. */
const WITH_VIEWS = {
    ...LISTING,
    commands: [
        ...LISTING.commands,
        { name: "view_put", ordered: true },
        { name: "view_rule", ordered: false },
        { name: "app_put", ordered: true },
        { name: "session_app_call", ordered: false },
        { name: "session_image", ordered: false },
        { name: "session_images_keep", ordered: false },
        { name: "attachments_root", ordered: true },
    ],
    views: 24_288,
};

/** An id as the Mac's server hands one out: 32 lowercase hex digits. */
const VIEW_ID = "0123456789abcdef0123456789abcdef";

describe("viewsAddress", () => {
    it("is the page's own host on the views port, the id its whole path", () => {
        expect(viewsAddress("100.101.12.34", 24_288, VIEW_ID)).toBe(
            `http://100.101.12.34:24288/${VIEW_ID}`,
        );
    });

    it("keeps an IPv6 host in brackets, and brackets one without", () => {
        expect(viewsAddress("[::1]", 24_288, VIEW_ID)).toBe(`http://[::1]:24288/${VIEW_ID}`);
        expect(viewsAddress("::1", 24_288, VIEW_ID)).toBe(`http://[::1]:24288/${VIEW_ID}`);
    });
});

describe("agents' documents in a window elsewhere", () => {
    it("loads a view from the views port on the page's host, with no token in its address", async () => {
        const { api, asked } = elsewhere((url) =>
            url === "/api" ? json(WITH_VIEWS) : json(VIEW_ID),
        );
        const address = await api.viewUrl("<p>hi</p>");
        expect(address).toBe(`http://100.101.12.34:24288/${VIEW_ID}`);
        expect(address).not.toContain("t0k");
        expect(asked.map(({ url }) => url)).toEqual(["/api", "/api/call/view_put"]);
        expect(JSON.parse(String(asked[1]?.init?.body))).toEqual({ document: "<p>hi</p>" });
    });

    it("loads an app from there too, under the id the Mac gave it, with what it may reach", async () => {
        const shown = { id: VIEW_ID, policy: "default-src 'none'", reaches: [], refused: [] };
        const { api, asked } = elsewhere((url) =>
            url === "/api" ? json(WITH_VIEWS) : json(shown),
        );
        const csp = { connect: [], resources: [], frames: [], base_uris: [] };
        const made = await api.appUrl(3, "toolu_1", "<html></html>", csp);
        expect(made).toEqual({ ...shown, address: `http://100.101.12.34:24288/${VIEW_ID}` });
        expect(made.address).not.toContain("t0k");
        expect(asked.at(-1)?.url).toBe("/api/call/app_put");
        expect(JSON.parse(String(asked.at(-1)?.init?.body))).toEqual({
            id: 3,
            toolUseId: "toolu_1",
            document: "<html></html>",
            csp,
        });
    });

    it("loads the check of what this browser keeps in from there as well, and hands on the rule", async () => {
        const said: unknown[] = [WITH_VIEWS, { check: VIEW_ID }, { rule: "after_press" }];
        const { api, asked } = elsewhere(() => json(said.shift()));
        expect(await api.viewRule("somewhere")).toEqual({
            check: `http://100.101.12.34:24288/${VIEW_ID}`,
        });
        const word = { swarmedViewListHeld: false };
        expect(await api.viewRule({ checked: word })).toEqual({ rule: "after_press" });
        expect(asked.map(({ url }) => url)).toEqual([
            "/api",
            "/api/call/view_rule",
            "/api/call/view_rule",
        ]);
        const found = asked.slice(1).map(({ init }) => JSON.parse(String(init?.body)));
        expect(found).toEqual([{ found: "somewhere" }, { found: { checked: word } }]);
    });

    it("is offered agents' views, apps and images by a Mac that serves them", async () => {
        const { api } = elsewhere((url) => (url === "/api" ? json(WITH_VIEWS) : json(null)));
        await api.remote?.connect();
        for (const command of WITH_VIEWS.commands.slice(LISTING.commands.length)) {
            expect(api.remote?.offers(command.name)).toBe(true);
        }
        expect(api.remote?.offers("view_open")).toBe(false);
        expect(api.remote?.offers("session_image_open")).toBe(false);
    });

    it("leaves views and apps to the Mac when it names no port for them", async () => {
        // The address is for the phone app alone, which serves it: a browser finds nothing there.
        const { views: _none, ...without } = WITH_VIEWS;
        const noPort = { ...without, views_address: "https://views.swarmed.invalid" };
        const { api, asked } = elsewhere((url) => (url === "/api" ? json(noPort) : json(VIEW_ID)));
        await api.remote?.connect();
        expect(api.remote?.offers("view_put")).toBe(false);
        expect(api.remote?.offers("app_put")).toBe(false);
        expect(api.remote?.offers("session_image")).toBe(true);
        await expect(api.viewUrl("<p>hi</p>")).rejects.toBe(ON_THE_MAC);
        const csp = { connect: [], resources: [], frames: [], base_uris: [] };
        await expect(api.appUrl(3, "toolu_1", "<html></html>", csp)).rejects.toBe(ON_THE_MAC);
        expect(asked.map(({ url }) => url)).toEqual(["/api"]);
    });
});

describe("a call larger than the Mac takes at once", () => {
    // What `sessionSend(4, text)` sends, as `tauri.ts` sends it, and its size in UTF-8.
    const text = "éé, then more";
    const sent = JSON.stringify({ id: 4, text, files: [], sessions: [], github: [], elements: [] });
    const bytes = new TextEncoder().encode(sent).length;
    const listing = (most: unknown) => ({ ...LISTING, max_body_bytes: most });

    it("is said in the Mac's words, from the most it takes", () => {
        expect(tooLargeSaid(8_388_608)).toBe("That is more than the Mac takes at once: 8 MB.");
        expect(tooLargeSaid(512 * 1024)).toBe("That is more than the Mac takes at once: 512 KB.");
    });

    it("is counted only when it might be over: a third of the limit long fits uncounted", () => {
        const counted: string[] = [];
        const bytes = (body: string) => {
            counted.push(body);
            return new TextEncoder().encode(body).length;
        };
        // Three bytes for each unit at most: 10 units fit 30 bytes whatever they are.
        expect(overLimit("€".repeat(10), 30, bytes)).toBe(false);
        expect(counted).toEqual([]);
        // One unit more might not, so it is counted: 11 euro signs take 33 bytes.
        expect(overLimit("€".repeat(11), 30, bytes)).toBe(true);
        expect(overLimit("e".repeat(11), 30, bytes)).toBe(false);
        expect(counted).toHaveLength(2);
    });

    it("is refused before it is sent, counted in UTF-8 bytes as it would go", async () => {
        // One byte short, though the text's length in characters would fit.
        expect(sent.length).toBeLessThan(bytes - 1);
        const most = bytes - 1;
        const { api, asked } = elsewhere((url) =>
            url === "/api" ? json(listing(most)) : json(null),
        );
        await expect(api.sessionSend(4, text)).rejects.toBe(tooLargeSaid(most));
        expect(asked.map(({ url }) => url)).toEqual(["/api"]);
    });

    it("is sent when it holds no more than that", async () => {
        const { api, asked } = elsewhere((url) =>
            url === "/api" ? json(listing(bytes)) : json(null),
        );
        await api.sessionSend(4, text);
        expect(asked.map(({ url }) => url)).toEqual(["/api", "/api/call/session_send"]);
        expect(String(asked[1]?.init?.body)).toBe(sent);
    });

    it("can be asked for beforehand: what the Mac named, once it was read", async () => {
        const named = async (most: unknown) => {
            const { api } = elsewhere(() => json(listing(most)));
            expect(api.remote?.maxBody()).toBeNull();
            await api.remote?.connect();
            return api.remote?.maxBody();
        };
        expect(await named(8_388_608)).toBe(8_388_608);
        expect(await named(undefined)).toBeNull();
        expect(await named(-5)).toBeNull();
    });

    it("is sent as it is when the Mac names no limit, or one that is no size", async () => {
        for (const most of [undefined, 0, -5, 1.5, "8388608"]) {
            const { api, asked } = elsewhere((url) =>
                url === "/api" ? json(listing(most)) : json(null),
            );
            await api.sessionSend(4, text);
            expect(asked.at(-1)?.url).toBe("/api/call/session_send");
        }
    });
});

describe("openHere", () => {
    it("opens a web or mail link in a tab of this browser", async () => {
        const opened: string[] = [];
        const open = (url: string) => void opened.push(url);
        await openHere({ open }, " https://example.com/pull/1 ");
        await openHere({ open }, "HTTP://example.com");
        await openHere({ open }, "mailto:someone@example.com");
        expect(opened).toEqual([
            "https://example.com/pull/1",
            "HTTP://example.com",
            "mailto:someone@example.com",
        ]);
    });

    it("opens nothing else, as the Mac opens nothing else", async () => {
        const opened: string[] = [];
        const open = (url: string) => void opened.push(url);
        await expect(openHere({ open }, "javascript:alert(1)")).rejects.toMatch(
            /only web and mail/,
        );
        await expect(openHere({ open }, "file:///etc/hosts")).rejects.toMatch(/only web and mail/);
        expect(opened).toEqual([]);
    });

    it("leaves a link to the Mac where it cannot open a tab", async () => {
        await expect(openHere({}, "https://example.com")).rejects.toBe(ON_THE_MAC);
    });
});

describe("takeLines", () => {
    it("keeps a line not yet ended for the next piece", () => {
        expect(takeLines("", '{"ping":1}\n{"sess')).toEqual({
            lines: ['{"ping":1}'],
            rest: '{"sess',
        });
        expect(takeLines('{"sess', 'ion":1}\r\n\n')).toEqual({
            lines: ['{"session":1}'],
            rest: "",
        });
    });
});

describe("a window elsewhere", () => {
    it("sends a command's arguments as tauri.ts does, with the token in a header", async () => {
        const { api, asked } = elsewhere(serving(() => json(null)));
        await api.sessionSend(4, "hi", ["/tmp/a.png"]);
        expect(asked.map(({ url }) => url)).toEqual(["/api", "/api/call/session_send"]);
        const [listing, call] = asked;
        expect(header(listing?.init, "Authorization")).toBe("Bearer t0k");
        expect(call?.init?.method).toBe("POST");
        expect(header(call?.init, "Authorization")).toBe("Bearer t0k");
        expect(JSON.parse(String(call?.init?.body))).toEqual({
            id: 4,
            text: "hi",
            files: ["/tmp/a.png"],
            sessions: [],
            github: [],
            elements: [],
        });
    });

    it("answers with what the Mac answered", async () => {
        const { api } = elsewhere(serving(() => json([{ id: 1, name: "storefront" }])));
        await expect(api.overview()).resolves.toEqual([{ id: 1, name: "storefront" }]);
        await expect(api.version()).resolves.toBe("0.9.0");
    });

    it("rejects with the Mac's words, as a string, as Tauri does", async () => {
        const { api } = elsewhere(serving(() => json({ error: "no session 9" }, 400)));
        await expect(api.sessionInterrupt(9)).rejects.toBe("no session 9");
    });

    it("refuses a command the Mac does not serve itself, asking it nothing", async () => {
        const { api, asked } = elsewhere(serving(() => json(null)));
        await expect(api.taskOpenEditor("storefront", "fix")).rejects.toBe(ON_THE_MAC);
        await expect(api.terminalOpen(1, 80, 24)).rejects.toBe(ON_THE_MAC);
        expect(asked.map(({ url }) => url)).toEqual(["/api"]);
        expect(api.remote?.offers("session_send")).toBe(true);
        expect(api.remote?.offers("terminal_open")).toBe(false);
    });

    it("answers what only the Mac's own window does itself, quietly", async () => {
        const { api, asked } = elsewhere(serving(() => json(null)));
        await expect(api.dictationAvailable()).resolves.toBe(false);
        await expect(api.dictationStop()).resolves.toBeUndefined();
        await expect(api.updateState()).resolves.toEqual({ state: "unknown" });
        await expect(api.linksWaiting()).resolves.toEqual([]);
        await expect(api.sessionWindows()).resolves.toEqual([]);
        await expect(api.pickFiles()).resolves.toEqual([]);
        await expect(api.pickFolder()).resolves.toBeNull();
        const stop = await api.onMenu(() => undefined);
        stop();
        expect(asked).toEqual([]);
    });

    it("sends a call that runs in order only once the one before it answered", async () => {
        let answerFirst: (response: Response) => void = () => undefined;
        const first = new Promise<Response>((done) => {
            answerFirst = done;
        });
        const { api, asked } = elsewhere(
            serving((url) => (url === "/api/call/session_send" ? first : json(null))),
        );
        const sent = api.sessionSend(1, "first");
        const stopped = api.sessionInterrupt(1);
        // One that runs as it comes does not wait.
        await api.overview();
        const urls = () => asked.map(({ url }) => url);
        await vi.waitFor(() => expect(urls()).toContain("/api/call/session_send"));
        expect(urls()).toContain("/api/call/overview");
        expect(urls()).not.toContain("/api/call/session_interrupt");
        answerFirst(json(null));
        await sent;
        await stopped;
        expect(urls().at(-1)).toBe("/api/call/session_interrupt");
    });

    it("goes on in order after a call in order failed", async () => {
        const { api, asked } = elsewhere(
            serving((url) =>
                url === "/api/call/session_send" ? json({ error: "busy" }, 409) : json(null),
            ),
        );
        await expect(api.sessionSend(1, "first")).rejects.toBe("busy");
        await expect(api.sessionInterrupt(1)).resolves.toBeNull();
        expect(asked.at(-1)?.url).toBe("/api/call/session_interrupt");
    });

    it("forgets a token the Mac refuses, and says pairing was lost", async () => {
        const { api, storage } = elsewhere(() => json({ error: "unknown token" }, 401));
        const heard: boolean[] = [];
        api.remote?.onPaired((paired) => heard.push(paired));
        expect(api.remote?.paired()).toBe(true);
        await expect(api.remote?.connect()).rejects.toBeTypeOf("string");
        expect(api.remote?.paired()).toBe(false);
        expect(storage.getItem(TOKEN_KEY)).toBeNull();
        expect(heard).toEqual([false]);
    });

    it("loses pairing on a 401 to a call too", async () => {
        const { api } = elsewhere(serving(() => json({ error: "revoked" }, 401)));
        await expect(api.overview()).rejects.toBeTypeOf("string");
        expect(api.remote?.paired()).toBe(false);
    });

    it("pairs with a code, sending no token, and keeps the one the Mac gives", async () => {
        const device = { id: 3, name: "iPhone", paired_at: 1, last_seen_at: null };
        const { api, asked, storage } = elsewhere(
            (url) => (url === "/api/pair" ? json({ token: "fresh", device }) : json(LISTING)),
            null,
        );
        const heard: boolean[] = [];
        api.remote?.onPaired((paired) => heard.push(paired));
        expect(api.remote?.paired()).toBe(false);
        await api.remote?.pair("K7PQ3MWX", "iPhone");
        expect(asked[0]?.url).toBe("/api/pair");
        expect(header(asked[0]?.init, "Authorization")).toBeUndefined();
        expect(JSON.parse(String(asked[0]?.init?.body))).toEqual({
            code: "K7PQ3MWX",
            name: "iPhone",
        });
        expect(storage.getItem(TOKEN_KEY)).toBe("fresh");
        expect(heard).toEqual([true]);
        await api.remote?.connect();
        expect(header(asked[1]?.init, "Authorization")).toBe("Bearer fresh");
    });

    it("rejects a code the Mac refuses with its words", async () => {
        const { api } = elsewhere(() => json({ error: "That code expired." }, 403), null);
        await expect(api.remote?.pair("AAAA2222", "iPad")).rejects.toBe("That code expired.");
        expect(api.remote?.paired()).toBe(false);
    });

    it("hears events whose lines are split across pieces", async () => {
        const stream = { current: null as ReturnType<typeof eventStream> | null };
        const { api } = elsewhere(
            serving((_url, init) => {
                stream.current = eventStream(init);
                return stream.current.response;
            }),
        );
        const events: SessionEvent[] = [];
        const hooks: string[] = [];
        await api.onSessionEvent((event) => events.push(event));
        await api.onHookOutput((output) => hooks.push(output.line));
        await vi.waitFor(() => expect(stream.current).not.toBeNull());
        const event = { session_id: 7, event: { type: "turn_ended" } };
        const line = JSON.stringify({ session: event });
        stream.current?.write(`{"ping":1}\n${line.slice(0, 9)}`);
        stream.current?.write(`${line.slice(9)}\n{"hook":{"project":"p","task":"t",`);
        stream.current?.write('"line":"fetching"}}\n');
        await vi.waitFor(() => expect(hooks).toEqual(["fetching"]));
        expect(events).toEqual([event]);
    });

    it("has the window read everything again on each link made, the first too", async () => {
        const streams: ReturnType<typeof eventStream>[] = [];
        const { api } = elsewhere(
            serving((_url, init) => {
                const stream = eventStream(init);
                streams.push(stream);
                return stream.response;
            }),
        );
        let lagged = 0;
        await api.onEventsLagged(() => {
            lagged += 1;
        });
        await vi.waitFor(() => expect(streams).toHaveLength(1));
        // The first link too: what was published after the window's first reads and before it
        // would be lost otherwise.
        await vi.waitFor(() => expect(lagged).toBe(1));
        streams[0]?.end();
        await vi.waitFor(() => expect(lagged).toBe(2));
        expect(streams).toHaveLength(2);
    });

    it("counts a link gone quiet as dead, and makes it again", async () => {
        const streams: ReturnType<typeof eventStream>[] = [];
        const { api } = elsewhere(
            serving((_url, init) => {
                const stream = eventStream(init);
                streams.push(stream);
                return stream.response;
            }),
            "t0k",
            { limits: { silence: 20 } },
        );
        let lagged = 0;
        await api.onEventsLagged(() => {
            lagged += 1;
        });
        await vi.waitFor(() => expect(lagged).toBeGreaterThanOrEqual(2));
        expect(streams.length).toBeGreaterThanOrEqual(2);
    });

    it("hears terminals, Claude Code's terminals, browsers and emulators over the events", async () => {
        const stream = { current: null as ReturnType<typeof eventStream> | null };
        const { api } = elsewhere(
            serving((_url, init) => {
                stream.current = eventStream(init);
                return stream.current.response;
            }),
        );
        const heard: string[] = [];
        await api.onTerminalOutput((output) => heard.push(`terminal ${output.data}`));
        await api.onClaudeTerminalOutput((output) => heard.push(`claude ${output.data}`));
        await api.onBrowserEvent((event) => heard.push(`browser ${event.kind}`));
        await api.onDeviceEvent((event) => heard.push(`device ${event.kind}`));
        await vi.waitFor(() => expect(stream.current).not.toBeNull());
        const output = (data: string) => ({ session_id: 4, data, offset: 0, ended: false, run: 0 });
        const lines = [
            { terminal: output("ls") },
            { claude_terminal: output("/model") },
            { browser: { kind: "console", task_id: 2, tab: "t1", line: null } },
            { device: { kind: "hidden", task_id: 2 } },
        ];
        stream.current?.write(lines.map((line) => `${JSON.stringify(line)}\n`).join(""));
        await vi.waitFor(() =>
            expect(heard).toEqual([
                "terminal ls",
                "claude /model",
                "browser console",
                "device hidden",
            ]),
        );
    });

    it("reads what the Mac serves again on each link made, before the window reads again", async () => {
        const streams: ReturnType<typeof eventStream>[] = [];
        const { api, asked } = elsewhere(
            serving((_url, init) => {
                const stream = eventStream(init);
                streams.push(stream);
                return stream.response;
            }),
        );
        await api.remote?.connect();
        const urls = () => asked.map(({ url }) => url);
        const readBefore: string[][] = [];
        await api.onEventsLagged(() => readBefore.push(urls()));
        await vi.waitFor(() => expect(readBefore).toHaveLength(1));
        expect(readBefore[0]).toEqual(["/api", "/api/events", "/api"]);
        streams[0]?.end();
        await vi.waitFor(() => expect(readBefore).toHaveLength(2));
        expect(readBefore[1]?.slice(-2)).toEqual(["/api/events", "/api"]);
    });

    it("tells of what the Mac serves changed, and only then, as terminals are turned on", async () => {
        const listed: Listed = { now: LISTING, refused: null };
        const { answer, streams } = changing(listed);
        const { api } = elsewhere(answer);
        await api.remote?.connect();
        let changed = 0;
        api.remote?.onOffersChanged(() => {
            changed += 1;
        });
        let lagged = 0;
        await api.onEventsLagged(() => {
            lagged += 1;
        });
        // The same as before: nothing to tell.
        await vi.waitFor(() => expect(lagged).toBe(1));
        expect(changed).toBe(0);
        expect(api.remote?.offers("terminal_open")).toBe(false);
        // Turned on, the Mac ends the link; the next one reads it.
        listed.now = WITH_SHELL;
        streams[0]?.end();
        await vi.waitFor(() => expect(lagged).toBe(2));
        expect(changed).toBe(1);
        expect(api.remote?.offers("terminal_open")).toBe(true);
        await expect(api.terminalOpen(1, 80, 24)).resolves.toBeDefined();
        // And off again.
        listed.now = LISTING;
        streams[1]?.end();
        await vi.waitFor(() => expect(lagged).toBe(3));
        expect(changed).toBe(2);
        await expect(api.terminalOpen(1, 80, 24)).rejects.toBe(ON_THE_MAC);
    });

    it("tells of what the Mac serves changed when a call reads it, its read after a link failed", async () => {
        const listed: Listed = { now: LISTING, refused: null };
        const { answer, streams } = changing(listed);
        const { api } = elsewhere(answer);
        let changed = 0;
        api.remote?.onOffersChanged(() => {
            changed += 1;
        });
        // The first read since pairing tells nothing.
        await api.remote?.connect();
        expect(changed).toBe(0);
        let lagged = 0;
        await api.onEventsLagged(() => {
            lagged += 1;
        });
        await vi.waitFor(() => expect(lagged).toBe(1));
        // Turned on, but the next link's read fails: nothing is known of it yet.
        listed.now = WITH_SHELL;
        listed.refused = 503;
        streams[0]?.end();
        await vi.waitFor(() => expect(lagged).toBe(2));
        expect(changed).toBe(0);
        expect(api.remote?.offers("terminal_open")).toBe(false);
        // The next call reads it, and says so.
        listed.refused = null;
        await expect(api.terminalOpen(1, 80, 24)).resolves.toBeDefined();
        expect(changed).toBe(1);
        expect(api.remote?.offers("terminal_open")).toBe(true);
    });

    it("stops following the events once the Mac refuses the token", async () => {
        const { api, asked } = elsewhere(serving(() => json({ error: "revoked" }, 401)));
        await api.onSessionEvent(() => undefined);
        await vi.waitFor(() => expect(api.remote?.paired()).toBe(false));
        const tries = asked.length;
        await new Promise((done) => setTimeout(done, 20));
        expect(asked).toHaveLength(tries);
    });
});

describe("a Mac that serves another UI", () => {
    const OWN = "a".repeat(64);
    const NEWER = "b".repeat(64);

    /** A page linked to a Mac whose listing the test changes, and how often it was told. */
    async function linked(ui: string | null | undefined) {
        const listed: Listed = { now: { ...LISTING, ui }, refused: null };
        const { answer, streams } = changing(listed);
        const { api } = elsewhere((url, init) =>
            url === "/api/pair" ? json({ token: "again" }) : answer(url, init),
        );
        let told = 0;
        let links = 0;
        api.remote?.onUiChanged(() => {
            told += 1;
        });
        await api.remote?.connect();
        await api.onEventsLagged(() => {
            links += 1;
        });
        await vi.waitFor(() => expect(links).toBe(1));
        /** The Mac was started again, serving `now`: its events end, and are linked to anew. */
        const again = async (now: string | null | undefined) => {
            const before = links;
            listed.now = { ...LISTING, ui: now };
            streams.at(-1)?.end();
            await vi.waitFor(() => expect(links).toBe(before + 1));
        };
        const drop = () => streams.at(-1)?.end();
        return { api, listed, again, drop, told: () => told };
    }

    it("is told once, never by the first listing nor by one that says the same", async () => {
        const { again, told } = await linked(OWN);
        await again(OWN);
        expect(told()).toBe(0);
        await again(NEWER);
        expect(told()).toBe(1);
        await again(OWN);
        await again("c".repeat(64));
        expect(told()).toBe(1);
    });

    it("is told by a listing that no longer names one, as an older Swarmed's", async () => {
        const { again, told } = await linked(OWN);
        await again(undefined);
        expect(told()).toBe(1);
    });

    it("is not told of by an older Swarmed that never named one, until one does", async () => {
        const { again, told } = await linked(undefined);
        await again(null);
        expect(told()).toBe(0);
        await again(OWN);
        expect(told()).toBe(1);
    });

    it("is known by the page's own UI still after pairing was lost and won again", async () => {
        const { api, listed, drop, told } = await linked(OWN);
        listed.refused = 401;
        drop();
        await vi.waitFor(() => expect(api.remote?.paired()).toBe(false));
        listed.refused = null;
        listed.now = { ...LISTING, ui: NEWER };
        expect(told()).toBe(0);
        await api.remote?.pair("K7PQ3MWX", "Phone");
        await api.remote?.connect();
        expect(told()).toBe(1);
    });

    it("tells one who listens later at once", async () => {
        const { api, again } = await linked(OWN);
        await again(NEWER);
        const later = vi.fn();
        api.remote?.onUiChanged(later);
        expect(later).toHaveBeenCalledTimes(1);
    });
});

describe("the calls under way", () => {
    it("are settled only once those that wait their turn were answered too", async () => {
        const answers: (() => void)[] = [];
        const { api, asked } = elsewhere(
            serving(
                () =>
                    new Promise((done) => {
                        answers.push(() => done(json(null)));
                    }),
            ),
        );
        const sends = [api.sessionSend(1, "one"), api.sessionSend(1, "two")];
        await vi.waitFor(() => expect(answers).toHaveLength(1));
        const settled = vi.fn();
        void api.remote?.settled().then(settled);
        answers[0]?.();
        await vi.waitFor(() => expect(answers).toHaveLength(2));
        await new Promise((done) => setTimeout(done, 150));
        expect(settled).not.toHaveBeenCalled();
        answers[1]?.();
        await Promise.all(sends);
        await vi.waitFor(() => expect(settled).toHaveBeenCalledTimes(1));
        expect(asked.filter(({ url }) => url !== "/api")).toHaveLength(2);
    });

    it("are not settled while the Mac cannot be reached, and are once it is linked to again", async () => {
        let down = true;
        const { settled, start, linkAgain } = await settling(() =>
            down ? Promise.reject(new TypeError("Failed to fetch")) : null,
        );
        start();
        await longer();
        expect(settled).not.toHaveBeenCalled();
        // Linked to again, and it does not answer yet.
        linkAgain();
        await longer();
        expect(settled).not.toHaveBeenCalled();
        down = false;
        linkAgain();
        await vi.waitFor(() => expect(settled).toHaveBeenCalledTimes(1));
    });

    it("are settled by the Mac linked to again, though the question before it still hangs", async () => {
        let hangs = true;
        const { api, held, settled, start, linkAgain } = await settling(() =>
            hangs ? new Promise(() => undefined) : null,
        );
        start();
        await longer();
        // It holds up no call: this one reaches the Mac.
        const sent = api.sessionSend(1, "meanwhile");
        await vi.waitFor(() => expect(held).toHaveLength(1));
        held[0]?.();
        await sent;
        expect(settled).not.toHaveBeenCalled();
        hangs = false;
        linkAgain();
        await vi.waitFor(() => expect(settled).toHaveBeenCalledTimes(1));
    });

    it("have the Mac asked again after a pause, while the link to it stays up", async () => {
        const attempts: number[] = [];
        let failing = 2;
        const { links, questions, settled, start } = await settling(
            () => {
                failing -= 1;
                return failing < 0 ? null : json({ error: "busy" }, 503);
            },
            (attempt) => {
                attempts.push(attempt);
                return 10;
            },
        );
        start();
        await vi.waitFor(() => expect(settled).toHaveBeenCalledTimes(1));
        expect(questions()).toHaveLength(3);
        expect(attempts).toEqual([0, 1, 2]);
        expect(links).toHaveBeenCalledTimes(1);
    });

    it("leave nothing waiting for the next link once the Mac answered", async () => {
        const { links, questions, settled, start, linkAgain } = await settling(() => null);
        start();
        await vi.waitFor(() => expect(settled).toHaveBeenCalledTimes(1));
        linkAgain();
        await vi.waitFor(() => expect(links).toHaveBeenCalledTimes(2));
        expect(questions().map(({ init }) => init?.signal?.aborted)).toEqual([false]);
    });

    it("count one made while the Mac is asked whether it answers", async () => {
        const answers: (() => void)[] = [];
        const { api, held, settled, start } = await settling(
            () => new Promise((done) => answers.push(() => done(json(LISTING)))),
        );
        start();
        await vi.waitFor(() => expect(answers).toHaveLength(1));
        const sent = api.sessionSend(1, "just now");
        await vi.waitFor(() => expect(held).toHaveLength(1));
        answers[0]?.();
        await longer();
        expect(settled).not.toHaveBeenCalled();
        held[0]?.();
        await sent;
        // Asked anew once the call was answered.
        await vi.waitFor(() => expect(answers).toHaveLength(2));
        expect(settled).not.toHaveBeenCalled();
        answers[1]?.();
        await vi.waitFor(() => expect(settled).toHaveBeenCalledTimes(1));
    });

    it("are waited for with nothing running once pairing is lost", async () => {
        vi.useFakeTimers();
        const { api, questions, settled, start } = await settling(() =>
            json({ error: "revoked" }, 401),
        );
        start();
        await vi.waitFor(() => expect(api.remote?.paired()).toBe(false));
        await vi.advanceTimersByTimeAsync(250);
        // Only the watch over the link gone quiet, which the Mac has not ended yet.
        expect(vi.getTimerCount()).toBe(1);
        expect(questions()).toHaveLength(1);
        expect(settled).not.toHaveBeenCalled();
    });

    it.each<[string, (api: Api, endLink: () => void) => Promise<void> | void]>([
        [
            "pairing is lost",
            async (api, endLink) => {
                await expect(api.sessionInterrupt(1)).rejects.toContain("pair it again");
                // As the Mac ends the link of a browser it no longer knows.
                endLink();
            },
        ],
        ["the page is done with", () => ends.at(-1)?.abort()],
    ])("leave no timer behind once %s in the pause before the next question", async (_, end) => {
        vi.useFakeTimers();
        // A minute before the next question, and no wait for the link itself, whose own timer
        // is not what this is about.
        const pauses = [60_000];
        const { api, questions, settled, start, linkAgain } = await settling(
            () => json({ error: "busy" }, 503),
            () => pauses.shift() ?? 0,
        );
        start();
        await vi.waitFor(() => expect(questions()).toHaveLength(1));
        // The pause, and the watch over a link gone quiet.
        await vi.waitFor(() => expect(vi.getTimerCount()).toBe(2));
        await end(api, linkAgain);
        await vi.waitFor(() => expect(vi.getTimerCount()).toBe(0));
        await vi.advanceTimersByTimeAsync(120_000);
        expect(questions()).toHaveLength(1);
        expect(settled).not.toHaveBeenCalled();
    });

    it("are settled at once with none, and by one that failed", async () => {
        const calls = new CallsUnderWay();
        await calls.settled();
        calls.run(() => Promise.reject(new Error("gone"))).catch(() => undefined);
        await calls.settled();
    });

    it("count one made just after another was answered, as a send of several calls", async () => {
        const calls = new CallsUnderWay();
        let second = false;
        void calls
            .run(async () => undefined)
            .then(() => new Promise((done) => setTimeout(done, 20)))
            .then(() =>
                calls.run(async () => {
                    await new Promise((done) => setTimeout(done, 150));
                    second = true;
                }),
            );
        await calls.settled();
        expect(second).toBe(true);
    });
});
