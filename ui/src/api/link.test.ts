import { type Answer, type Asked, createServer, type Server } from "node:http";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AnswerLost, type Api, LinkError, type LinkStanding, NotSent } from "./client";
import { createHttpApi, TOKEN_KEY, type Transport } from "./http";
import type { LinkLimits } from "./linkStanding";

// The link over a real server on this machine, stopped and started again as a Mac that sleeps, or
// a phone that leaves its network. `http.test.ts` has what the link says and reads; here is what
// becomes of what someone presses before, during and after.

/** What the Mac here serves: what changes something runs in order, but for sending. */
const COMMANDS = [
    { name: "overview", ordered: false },
    { name: "session_send", ordered: false },
    { name: "session_allow", ordered: true },
    { name: "session_interrupt", ordered: true },
];

/** How often its events ping, in milliseconds. */
const PING = 15;

/** A Mac of the test's own, on a port that stays its own as it is stopped and started. */
class Mac {
    /** The commands that reached it, in the order they came. */
    readonly got: string[] = [];
    /** How often it was asked what it serves, and for its events. */
    readonly asked = { listing: 0, events: 0 };
    /** Commands taken and not answered until `answerHeld`. */
    readonly holds = new Set<string>();
    /** Commands whose connection is cut off instead of answered. */
    readonly cuts = new Set<string>();
    /** Whether it takes every request and says nothing, as one that fell asleep. */
    mute = false;
    pings = true;
    port = 0;
    private server: Server | null = null;
    private held: Answer[] = [];
    private readonly streams = new Set<Answer>();
    private readonly pinging = setInterval(() => {
        if (this.pings && !this.mute) {
            for (const stream of this.streams) {
                stream.write('{"ping":1}\n');
            }
        }
    }, PING);

    start(): Promise<void> {
        const server = createServer((asked, to) => this.answer(asked, to));
        this.server = server;
        return new Promise((done) => {
            server.listen(this.port, "127.0.0.1", () => {
                this.port = server.address()?.port ?? 0;
                done();
            });
        });
    }

    async stop(): Promise<void> {
        const { server } = this;
        this.server = null;
        this.streams.clear();
        this.held = [];
        await new Promise<void>((done) => {
            if (server === null) {
                done();
                return;
            }
            server.close(done);
            server.closeAllConnections();
        });
    }

    async end(): Promise<void> {
        clearInterval(this.pinging);
        await this.stop();
    }

    /** Ends every link, as the Mac does when what it serves changes. */
    endLinks() {
        for (const stream of this.streams) {
            stream.end();
        }
        this.streams.clear();
    }

    /** Breaks every link off, as a network does that drops one connection and not the others. */
    breakLinks() {
        for (const stream of this.streams) {
            stream.destroy();
        }
        this.streams.clear();
    }

    answerHeld() {
        for (const to of this.held.splice(0)) {
            said(to, null);
        }
    }

    private answer(asked: Asked, to: Answer) {
        asked.resume();
        const url = asked.url ?? "";
        const command = url.replace("/api/call/", "");
        if (command !== url) {
            this.got.push(command);
        }
        if (this.mute) {
            return;
        }
        if (this.cuts.has(command)) {
            asked.destroy();
        } else if (this.holds.has(command)) {
            this.held.push(to);
        } else if (url === "/api/events") {
            this.asked.events += 1;
            to.writeHead(200, { "Content-Type": "application/x-ndjson" });
            to.write('{"ping":1}\n');
            this.streams.add(to);
        } else if (url === "/api") {
            this.asked.listing += 1;
            said(to, { version: "0.9.0", commands: COMMANDS });
        } else {
            said(to, null);
        }
    }
}

function said(to: Answer, body: unknown) {
    to.writeHead(200, { "Content-Type": "application/json" }).end(JSON.stringify(body));
}

/** Short enough for a test, and far enough apart to tell which one ran out. */
const SHORT: LinkLimits = {
    silence: 200,
    attempt: 150,
    answer: 100,
    ping: 100,
    recent: 60_000,
    hangs: 0,
};

const macs: Mac[] = [];
const ends: AbortController[] = [];

afterEach(async () => {
    for (const end of ends.splice(0)) {
        end.abort();
    }
    await Promise.all(macs.splice(0).map((mac) => mac.end()));
});

interface Page {
    api: Api;
    mac: Mac;
    /** How the link stands. */
    now: () => LinkStanding;
    /** Every value it took, one after the other. */
    values: LinkStanding[];
    /** The page comes back into view, or the network changes. */
    doubt: () => void;
}

/**
 * A page over a Mac just started, with whatever `mac` and `more` say otherwise. `asks` is told of
 * every request.
 */
async function page(
    mac: Partial<Pick<Mac, "mute" | "pings">> = {},
    more: Partial<Transport> = {},
    asks: (init?: RequestInit) => void = () => undefined,
): Promise<Page> {
    const real = Object.assign(new Mac(), mac);
    macs.push(real);
    await real.start();
    const end = new AbortController();
    ends.push(end);
    let doubt = () => undefined as undefined;
    const api = createHttpApi({
        fetch: (url, init) => {
            asks(init);
            return fetch(`http://127.0.0.1:${real.port}${url}`, init);
        },
        storage: {
            getItem: (key) => (key === TOKEN_KEY ? "t0k" : null),
            setItem: () => undefined,
            removeItem: () => undefined,
        },
        hostname: "127.0.0.1",
        retryIn: () => 10,
        limits: SHORT,
        signal: end.signal,
        onDoubt: (listener) => {
            doubt = () => void listener();
            return () => undefined;
        },
        ...more,
    });
    const { remote } = api;
    if (!remote) {
        throw new Error("a window elsewhere has a link");
    }
    const values: LinkStanding[] = [];
    remote.onStanding(() => values.push(remote.standing()));
    await api.onEventsLagged(() => undefined);
    return { api, mac: real, now: remote.standing, values, doubt: () => doubt() };
}

/** `page`, once its link was made. */
async function linked(...how: Parameters<typeof page>): Promise<Page> {
    const made = await page(...how);
    await vi.waitFor(() => expect(made.mac.asked.listing).toBe(1));
    await made.api.remote?.connect();
    await vi.waitFor(() => expect(made.now()).toEqual({ up: true }));
    return made;
}

const isUp = ({ now }: Page) => vi.waitFor(() => expect(now()).toEqual({ up: true }));
const isDown = ({ now }: Page) => vi.waitFor(() => expect(now()).toMatchObject({ up: false }));

/** Long enough for anything kept back to have been sent, were it still to be. */
const later = () => new Promise((done) => setTimeout(done, 80));

/** Has `call` handled from now on, so that one refused before it is looked at fails no test. */
function pressed(call: Promise<unknown>): Promise<unknown> {
    call.catch(() => undefined);
    return call;
}

describe("a Mac that is stopped and started again", () => {
    it("is said not to answer since it was last heard, until it is back by itself", async () => {
        const one = await linked();
        const before = Date.now();
        await one.mac.stop();
        await isDown(one);
        const down = one.now();
        expect(down).toMatchObject({ kind: "silent" });
        expect(down.up ? 0 : down.since).toBeLessThanOrEqual(Date.now());
        expect(down.up ? 0 : down.since).toBeGreaterThan(before - SHORT.silence);
        await later();
        // However often it was tried since, it was heard from no later.
        expect(one.now()).toMatchObject({ since: down.up ? 0 : down.since });
        expect(one.values.some((value) => !value.up && value.trying)).toBe(true);
        await one.mac.start();
        await isUp(one);
    });

    it("gets nothing later that was pressed while it was gone", async () => {
        const one = await linked();
        await one.mac.stop();
        await isDown(one);
        await expect(one.api.sessionSend(1, "hi")).rejects.toBeInstanceOf(NotSent);
        await expect(one.api.sessionInterrupt(1)).rejects.toBeInstanceOf(NotSent);
        await one.mac.start();
        await isUp(one);
        await later();
        expect(one.mac.got).toEqual([]);
        // And takes what is pressed from then on.
        await one.api.sessionInterrupt(1);
        expect(one.mac.got).toEqual(["session_interrupt"]);
    });

    it("gets nothing later that waited its turn as it went", async () => {
        const one = await linked();
        one.mac.holds.add("session_interrupt");
        const first = pressed(one.api.sessionInterrupt(1));
        await vi.waitFor(() => expect(one.mac.got).toEqual(["session_interrupt"]));
        const second = pressed(one.api.sessionInterrupt(2));
        const third = pressed(one.api.sessionInterrupt(3));
        await one.mac.stop();
        // The first reached it, and may be done or not; the others did not.
        await expect(first).rejects.toBeInstanceOf(AnswerLost);
        await expect(second).rejects.toBeInstanceOf(NotSent);
        await expect(third).rejects.toBeInstanceOf(NotSent);
        await one.mac.start();
        await isUp(one);
        await later();
        expect(one.mac.got).toEqual(["session_interrupt"]);
    });

    it("is read from as soon as it can be, however the link stands", async () => {
        const one = await linked();
        await one.mac.stop();
        await isDown(one);
        await expect(one.api.overview()).rejects.toBeInstanceOf(LinkError);
        await expect(one.api.overview()).rejects.not.toBeInstanceOf(AnswerLost);
        await one.mac.start();
        await expect(one.api.overview()).resolves.toBeNull();
    });
});

/** A request the page made, which waits until the test answers it or refuses it. */
interface Waiting {
    path: string;
    answer: (body: BodyInit, status?: number) => void;
    refuse: () => void;
}

/** A page whose requests are answered by hand, so that the test says what comes before what. */
class ByHand {
    private readonly waiting: Waiting[] = [];
    readonly api = createHttpApi({
        fetch: (path, init) =>
            new Promise<Response>((done, failed) => {
                const refuse = () => failed(new TypeError("Failed to fetch"));
                init?.signal?.addEventListener("abort", refuse);
                const answer = (body: BodyInit, status = 200) =>
                    done(new Response(body, { status }));
                this.waiting.push({ path, answer, refuse });
            }),
        storage: { getItem: () => "t0k", setItem: () => undefined, removeItem: () => undefined },
        hostname: "127.0.0.1",
        retryIn: () => PAUSE,
        limits: SHORT,
        signal: endedAfterwards(),
    });

    /** The next request for `path`, once the page made it. */
    async asked(path: string): Promise<Waiting> {
        await vi.advanceTimersByTimeAsync(0);
        const at = this.waiting.findIndex((one) => one.path === path);
        const [found] = at < 0 ? [] : this.waiting.splice(at, 1);
        if (found === undefined) {
            throw new Error(`the page did not ask for ${path}`);
        }
        return found;
    }

    /** Opens the page, which knows what the Mac serves, with its first try at the link under way. */
    async open(): Promise<Waiting> {
        await this.api.onEventsLagged(() => undefined);
        const connected = this.api.remote?.connect();
        await this.list();
        await connected;
        return this.asked("/api/events");
    }

    async list() {
        (await this.asked("/api")).answer(JSON.stringify({ version: "0.9.0", commands: COMMANDS }));
    }

    /** Has the Mac take `attempt`, and the link made. */
    async link(attempt: Waiting) {
        attempt.answer(new ReadableStream());
        await this.list();
        await vi.advanceTimersByTimeAsync(0);
        expect(this.api.remote?.standing()).toEqual({ up: true });
    }
}

function endedAfterwards(): AbortSignal {
    const end = new AbortController();
    ends.push(end);
    return end.signal;
}

/** How long that page waits before it tries again, in milliseconds. */
const PAUSE = 10;

/** What became of `call` by now. */
async function by(call: Promise<unknown>): Promise<unknown> {
    const soon = vi.advanceTimersByTimeAsync(0).then(() => "still open");
    return Promise.race([call.catch((error: unknown) => error), soon]);
}

describe("a try at the link that began while the Mac was away, and is refused once it is back", () => {
    beforeEach(() => void vi.useFakeTimers());
    afterEach(() => void vi.useRealTimers());

    /** A page that lost its link and tries again, with that try under way. */
    async function tryingAgain() {
        const page = new ByHand();
        (await page.open()).refuse();
        await vi.advanceTimersByTimeAsync(PAUSE);
        return { page, attempt: await page.asked("/api/events") };
    }

    it("leaves what was sent since it began its answer", async () => {
        const { page, attempt } = await tryingAgain();
        await vi.advanceTimersByTimeAsync(1);
        const read = pressed(page.api.overview());
        const sent = await page.asked("/api/call/overview");
        attempt.refuse();
        expect(await by(read)).toBe("still open");
        sent.answer("null");
        await expect(read).resolves.toBeNull();
    });

    it("gives up what was sent before it began", async () => {
        const page = new ByHand();
        (await page.open()).refuse();
        await vi.advanceTimersByTimeAsync(1);
        const read = pressed(page.api.overview());
        await page.asked("/api/call/overview");
        await vi.advanceTimersByTimeAsync(PAUSE);
        const attempt = await page.asked("/api/events");
        expect(await by(read)).toBe("still open");
        attempt.refuse();
        expect(await by(read)).toBeInstanceOf(LinkError);
    });

    it("leaves nothing open for ever that the Mac does not answer, once the link is made", async () => {
        const { page, attempt } = await tryingAgain();
        const read = pressed(page.api.overview());
        await page.asked("/api/call/overview");
        attempt.refuse();
        await vi.advanceTimersByTimeAsync(PAUSE);
        await page.link(await page.asked("/api/events"));
        expect(await by(read)).toBe("still open");
        await vi.advanceTimersByTimeAsync(SHORT.silence);
        expect(await by(read)).toBeInstanceOf(LinkError);
    });

    it("nor where the Mac then says that this browser is not paired", async () => {
        const { page, attempt } = await tryingAgain();
        const read = pressed(page.api.overview());
        await page.asked("/api/call/overview");
        attempt.refuse();
        await vi.advanceTimersByTimeAsync(PAUSE);
        (await page.asked("/api/events")).answer("", 401);
        await vi.advanceTimersByTimeAsync(SHORT.silence);
        expect(await by(read)).toBeInstanceOf(LinkError);
    });

    it("leaves a change its answer that was pressed as the page opened, and sends none after it", async () => {
        const page = new ByHand();
        const attempt = await page.open();
        const first = pressed(page.api.sessionInterrupt(1));
        const sent = await page.asked("/api/call/session_interrupt");
        const second = pressed(page.api.sessionInterrupt(2));
        attempt.refuse();
        expect(await by(first)).toBe("still open");
        sent.answer("null");
        await expect(first).resolves.toBeNull();
        await expect(second).rejects.toBeInstanceOf(NotSent);
        await expect(page.asked("/api/call/session_interrupt")).rejects.toThrow("did not ask");
    });

    it("says of such a change that its answer was lost, where none comes", async () => {
        const page = new ByHand();
        const attempt = await page.open();
        const change = pressed(page.api.sessionInterrupt(1));
        await page.asked("/api/call/session_interrupt");
        attempt.refuse();
        await vi.advanceTimersByTimeAsync(PAUSE);
        await page.link(await page.asked("/api/events"));
        await vi.advanceTimersByTimeAsync(SHORT.silence);
        expect(await by(change)).toBeInstanceOf(AnswerLost);
        // And what is pressed from then on goes out.
        const next = pressed(page.api.sessionInterrupt(2));
        (await page.asked("/api/call/session_interrupt")).answer("null");
        await expect(next).resolves.toBeNull();
    });
});

describe("a Mac that goes quiet with its connections open", () => {
    it("gets nothing later that waited behind a call it never answered", async () => {
        const one = await linked();
        one.mac.mute = true;
        const first = pressed(one.api.sessionInterrupt(1));
        await vi.waitFor(() => expect(one.mac.got).toEqual(["session_interrupt"]));
        const second = pressed(one.api.sessionInterrupt(2));
        await expect(first).rejects.toBeInstanceOf(AnswerLost);
        await expect(second).rejects.toBeInstanceOf(NotSent);
        one.mac.mute = false;
        await isUp(one);
        await later();
        expect(one.mac.got).toEqual(["session_interrupt"]);
    });

    it("gets nothing later that waited for what it serves", async () => {
        const one = await page({ mute: true });
        // Pressed as the page opens, when nothing speaks against the link yet.
        expect(one.now()).toEqual({ up: true });
        await expect(one.api.sessionSend(1, "hi")).rejects.toBeInstanceOf(NotSent);
        expect(one.now()).toMatchObject({ up: false });
        one.mac.mute = false;
        await isUp(one);
        await later();
        expect(one.mac.got).toEqual([]);
    });

    it("is tried again at once when asked, also in place of a try that hangs", async () => {
        const never = { ...SHORT, attempt: 60_000 };
        const one = await linked({}, { retryIn: () => 60_000, limits: never });
        await one.mac.stop();
        await isDown(one);
        await vi.waitFor(() => expect(one.now()).toMatchObject({ trying: false }));
        one.mac.mute = true;
        await one.mac.start();
        one.api.remote?.retry();
        await vi.waitFor(() => expect(one.now()).toMatchObject({ trying: true }));
        await later();
        // It took the try and says nothing to it, now or later.
        one.mac.mute = false;
        await later();
        expect(one.now()).toMatchObject({ up: false, trying: true });
        one.api.remote?.retry();
        await isUp(one);
    });
});

describe("a link that only ended", () => {
    it("leaves what was sent its answer, as when what the Mac serves changes", async () => {
        const one = await linked({}, { limits: { ...SHORT, silence: 5000 } });
        one.mac.holds.add("session_send");
        const sent = pressed(one.api.sessionSend(1, "hi"));
        await vi.waitFor(() => expect(one.mac.got).toEqual(["session_send"]));
        one.mac.endLinks();
        await vi.waitFor(() => expect(one.mac.asked.events).toBe(2));
        await isUp(one);
        expect(one.values).toContainEqual(expect.objectContaining({ up: false }));
        await later();
        one.mac.answerHeld();
        await expect(sent).resolves.toBeNull();
    });

    it("has no call that is never answered hold up what is pressed from then on", async () => {
        const one = await linked();
        one.mac.holds.add("session_interrupt");
        const first = pressed(one.api.sessionInterrupt(1));
        await vi.waitFor(() => expect(one.mac.got).toEqual(["session_interrupt"]));
        one.mac.breakLinks();
        await vi.waitFor(() => expect(one.mac.asked.events).toBe(2));
        await isUp(one);
        const second = pressed(one.api.sessionInterrupt(2));
        await expect(first).rejects.toBeInstanceOf(AnswerLost);
        // It would go out long after it was pressed, with nothing to say that it had not yet.
        await expect(second).rejects.toBeInstanceOf(NotSent);
        await expect(second).rejects.toThrow("the Mac did not answer what came before it");
        expect(one.now()).toEqual({ up: true });
        expect(one.mac.got).toEqual(["session_interrupt"]);
        await expect(one.api.sessionAllow(1, "r")).resolves.toBeNull();
        expect(one.mac.got).toEqual(["session_interrupt", "session_allow"]);
    });
});

describe("a call that fails while the link is thought up", () => {
    it("has the Mac asked whether it is there, and keeps the link if so", async () => {
        const one = await linked();
        one.mac.cuts.add("session_interrupt");
        await expect(one.api.sessionInterrupt(1)).rejects.toBeInstanceOf(AnswerLost);
        expect(one.now()).toMatchObject({ up: false, trying: true });
        await isUp(one);
        expect(one.mac.asked).toEqual({ listing: 2, events: 1 });
    });

    it("has what waited behind it sent once the Mac said that it is there", async () => {
        const one = await linked();
        one.mac.cuts.add("session_interrupt");
        const first = pressed(one.api.sessionInterrupt(1));
        const second = pressed(one.api.sessionAllow(1, "r").then(() => one.mac.asked.listing));
        await expect(first).rejects.toBeInstanceOf(AnswerLost);
        await expect(second).resolves.toBe(2);
        expect(one.mac.got).toEqual(["session_interrupt", "session_allow"]);
    });
});

describe("a page back in view", () => {
    it("is down at once, and up once the Mac answered over the link it had", async () => {
        const one = await linked();
        one.doubt();
        expect(one.now()).toMatchObject({ up: false, trying: true });
        await isUp(one);
        expect(one.mac.asked).toEqual({ listing: 2, events: 1 });
    });

    it("still sends what is pressed while the link it had is only asked about", async () => {
        const one = await linked();
        one.doubt();
        await one.api.sessionInterrupt(1);
        await isUp(one);
        await later();
        expect(one.mac.got).toEqual(["session_interrupt"]);
        expect(one.mac.asked.events).toBe(1);
    });

    it("never sends what still waited its turn as that link proved dead", async () => {
        const one = await linked();
        one.mac.mute = true;
        const first = pressed(one.api.sessionInterrupt(1));
        await vi.waitFor(() => expect(one.mac.got).toEqual(["session_interrupt"]));
        one.doubt();
        const second = pressed(one.api.sessionInterrupt(2));
        await expect(first).rejects.toBeInstanceOf(AnswerLost);
        await expect(second).rejects.toBeInstanceOf(NotSent);
        one.mac.mute = false;
        await isUp(one);
        await later();
        expect(one.mac.got).toEqual(["session_interrupt"]);
    });

    it("makes a new link where the old one says nothing though the Mac answers", async () => {
        const one = await linked({ pings: false }, { limits: { ...SHORT, silence: 60_000 } });
        one.doubt();
        await vi.waitFor(() => expect(one.mac.asked.events).toBe(2));
        await isUp(one);
    });

    it("makes a new link at once where the Mac was not heard from lately", async () => {
        const one = await linked(
            {},
            { retryIn: () => 60_000, limits: { ...SHORT, recent: 0, answer: 60 } },
        );
        one.mac.holds.add("overview").add("session_send").add("session_interrupt");
        const read = pressed(one.api.overview());
        const slow = pressed(one.api.sessionInterrupt(1));
        await vi.waitFor(() => expect(one.mac.got).toHaveLength(2));
        one.doubt();
        await expect(one.api.sessionInterrupt(2)).rejects.toBeInstanceOf(NotSent);
        await isUp(one);
        expect(one.mac.got).toHaveLength(2);
        expect(one.mac.asked.events).toBe(2);
        // What was sent over the old link is not waited for without end.
        await expect(read).rejects.toBeInstanceOf(LinkError);
        await expect(slow).rejects.toBeInstanceOf(AnswerLost);
    });

    it("still gets the answer to what was sent just before, over the new link too", async () => {
        const one = await linked({}, { limits: { ...SHORT, recent: 0, answer: 5000 } });
        one.mac.holds.add("session_send");
        const sent = pressed(one.api.sessionSend(1, "hi"));
        await vi.waitFor(() => expect(one.mac.got).toHaveLength(1));
        one.doubt();
        await isUp(one);
        one.mac.answerHeld();
        await expect(sent).resolves.toBeNull();
    });

    it("gives nothing up any more once the link is ended for good", async () => {
        const end = new AbortController();
        ends.push(end);
        const signals: (AbortSignal | null | undefined)[] = [];
        const one = await linked(
            {},
            { limits: { ...SHORT, recent: 0 }, signal: end.signal },
            (init) => signals.push(init?.signal),
        );
        one.mac.holds.add("session_send");
        pressed(one.api.sessionSend(1, "hi"));
        await vi.waitFor(() => expect(one.mac.got).toHaveLength(1));
        const sent = signals.at(-1);
        one.doubt();
        await isUp(one);
        end.abort();
        await later();
        await later();
        expect(sent?.aborted).toBe(false);
    });
});

describe("a device that says it has no network", () => {
    it("is named as the cause only once the Mac is in fact out of reach", async () => {
        const one = await linked({}, { cause: () => "offline" });
        // A Mac reaches itself without a network.
        one.doubt();
        expect(one.now()).toMatchObject({ kind: "silent", trying: true });
        await isUp(one);
        await one.mac.stop();
        await vi.waitFor(() => expect(one.now()).toMatchObject({ kind: "offline" }));
    });
});
