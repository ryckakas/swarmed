import { type Answer, type Asked, createServer, type Server } from "node:http";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AnswerGone, AnswerLost, type Api, LinkError, type LinkStanding, NotSent } from "./client";
import { createHttpApi, TOKEN_KEY, type Transport } from "./http";
import type { LinkLimits } from "./linkStanding";
import type { TaskStart } from "./types";

// The link over a real server on this machine, stopped and started again as a Mac that sleeps, or
// a phone that leaves its network. `http.test.ts` has what the link says and reads; here is what
// becomes of what someone presses before, during and after.

/** What the Mac here serves: what changes something runs in order, but for sending. */
const COMMANDS = [
    { name: "overview", ordered: false },
    { name: "session_send", ordered: false },
    { name: "session_allow", ordered: true },
    { name: "session_interrupt", ordered: true },
    { name: "session_mark_read", ordered: false },
    { name: "task_start", ordered: false },
];

/** What a call answers where the test says nothing else. */
interface Outcome {
    status: number;
    body: unknown;
}
const NOTHING: Outcome = { status: 200, body: null };

/** The two headers a press is named by, as they came. */
interface Named {
    key: string | undefined;
    run: string | undefined;
}

/**
 * What a question gets instead of an answer: a status, or its connection cut off. As a function,
 * what is to happen just before the Mac says that it cannot tell now.
 */
type Unsaid = number | "cut" | (() => void);

/** How a press stands with the Mac here, and what it answers or answered. */
interface Known {
    is: "runs" | "done" | "gone" | "void";
    outcome: Outcome;
}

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
    /** Commands that never reach it: their connection is cut off on the way. */
    readonly drops = new Set<string>();
    /** What a command answers, where not nothing. */
    readonly answers = new Map<string, Outcome>();
    /** The run it names; without one it is an older Mac, which knows no presses. */
    run: string | null = null;
    /** How each call was named, and each question about one, in the order they came. */
    readonly named: (Named & { command: string })[] = [];
    readonly questions: Named[] = [];
    /** What becomes of the next questions, one after the other. */
    readonly unsaid: Unsaid[] = [];
    /** Every address it was asked for. */
    readonly addresses: string[] = [];
    private readonly presses = new Map<string, Known>();
    private asking: { key: string; to: Answer }[] = [];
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
        for (const known of this.presses.values()) {
            if (known.is === "runs") {
                known.is = "done";
            }
        }
        for (const { key, to } of this.asking.splice(0)) {
            this.sayOf(key, to);
        }
    }

    /** It no longer keeps what the presses so far answered. */
    forgetAnswers() {
        for (const known of this.presses.values()) {
            known.is = known.is === "done" ? "gone" : known.is;
        }
    }

    /** What `command` gets that arrives named as `named` says: whether it is run, and how it ends. */
    take(command: string, { key, run }: Named): Outcome {
        const refused = (press: string) => ({ status: 409, body: { error: "No.", press } });
        if (key !== undefined && run !== this.run) {
            return refused("another_run");
        }
        const known = key === undefined ? undefined : this.presses.get(key)?.is;
        if (known === "void" || known === "gone") {
            return refused(known === "void" ? "void" : "answer_gone");
        }
        this.got.push(command);
        const outcome = this.answers.get(command) ?? NOTHING;
        if (key !== undefined) {
            this.presses.set(key, { is: this.holds.has(command) ? "runs" : "done", outcome });
        }
        return outcome;
    }

    private askedAfter({ key = "", run }: Named, to: Answer) {
        const unsaid = this.unsaid.shift();
        if (unsaid === "cut") {
            to.destroy();
        } else if (typeof unsaid === "function") {
            unsaid();
            said(to, { error: "Not now." }, 503);
        } else if (unsaid !== undefined) {
            said(to, { error: "Not now." }, unsaid);
        } else if (run !== this.run) {
            said(to, { press: "another_run" });
        } else {
            this.sayOf(key, to);
        }
    }

    private sayOf(key: string, to: Answer) {
        const known = this.presses.get(key) ?? { is: "void", outcome: NOTHING };
        this.presses.set(key, known);
        const { status, body } = known.outcome;
        if (known.is === "runs") {
            this.asking.push({ key, to });
        } else if (known.is === "void") {
            said(to, { press: "not_done" });
        } else if (known.is === "gone") {
            said(to, { press: "answer_gone" });
        } else {
            said(to, { press: "done", status, answer: body });
        }
    }

    private answer(asked: Asked, to: Answer) {
        asked.resume();
        const url = asked.url ?? "";
        const command = url.replace("/api/call/", "");
        this.addresses.push(url);
        const { "swarmed-press": key, "swarmed-run": run } = asked.headers;
        if (command !== url) {
            this.called(command, { key, run }, asked, to);
        } else if (!this.mute) {
            this.other(url, { key, run }, to);
        }
    }

    private called(command: string, named: Named, asked: Asked, to: Answer) {
        this.named.push({ command, ...named });
        if (this.drops.has(command)) {
            asked.destroy();
            return;
        }
        const { status, body } = this.take(command, named);
        if (this.mute) {
            return;
        }
        if (this.cuts.has(command)) {
            asked.destroy();
        } else if (this.holds.has(command)) {
            this.held.push(to);
        } else {
            said(to, body, status);
        }
    }

    private other(url: string, named: Named, to: Answer) {
        if (url === "/api/press") {
            this.questions.push(named);
            this.askedAfter(named, to);
        } else if (url === "/api/events") {
            this.asked.events += 1;
            to.writeHead(200, { "Content-Type": "application/x-ndjson" });
            to.write('{"ping":1}\n');
            this.streams.add(to);
        } else if (url === "/api") {
            this.asked.listing += 1;
            said(to, { version: "0.9.0", commands: COMMANDS, run: this.run });
        } else {
            said(to, null);
        }
    }
}

function said(to: Answer, body: unknown, status = 200) {
    to.writeHead(status, { "Content-Type": "application/json" }).end(JSON.stringify(body));
}

/** Short enough for a test, and far enough apart to tell which one ran out. */
const SHORT: LinkLimits = {
    silence: 200,
    attempt: 150,
    answer: 100,
    ping: 100,
    recent: 60_000,
    hangs: 0,
    foundOut: 400,
    askAgain: 10,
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
    mac: Partial<Pick<Mac, "mute" | "pings" | "run">> = {},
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

/** Starts a task, a press whose answer is used. */
function start({ api }: Page): Promise<unknown> {
    const setup = {} as TaskStart["setup"];
    return api.taskStart("shop", "fix", { setup } as TaskStart);
}

describe("a press whose answer was lost", () => {
    const RUN = "run-1";
    const pressing = (more: Partial<Transport> = {}, asks?: (init?: RequestInit) => void) =>
        linked({ run: RUN }, more, asks);
    /** What tells that the answer to `call` is looked for. */
    const soughtFor = ({ api }: Page, call: Promise<unknown>) => {
        const told = vi.fn();
        api.remote?.whenSought(call, told);
        return told;
    };

    it("is answered as the Mac says it was, and is sent once", async () => {
        const one = await pressing();
        one.mac.cuts.add("task_start");
        one.mac.answers.set("task_start", { status: 200, body: { session: 7 } });
        const call = start(one);
        const told = soughtFor(one, call);
        await expect(call).resolves.toEqual({ session: 7 });
        expect(told).toHaveBeenCalledTimes(1);
        await later();
        expect(one.mac.got).toEqual(["task_start"]);
        expect(one.mac.named).toHaveLength(1);
        // Asked by the very name it went out with.
        const [{ key, run } = { key: "", run: "" }] = one.mac.named;
        expect(key).toMatch(/^[0-9a-f]{32}$/);
        expect(run).toBe(RUN);
        expect(one.mac.questions).toEqual([{ key, run }]);
    });

    it("is refused in the command's own words where it was", async () => {
        const one = await pressing();
        one.mac.cuts.add("session_send");
        one.mac.answers.set("session_send", { status: 422, body: { error: "the agent is gone" } });
        await expect(one.api.sessionSend(1, "hi")).rejects.toBe("the agent is gone");
    });

    it("is said not to be sent where it never arrived, and starts nothing if it does later", async () => {
        const one = await pressing();
        one.mac.drops.add("session_send");
        const call = one.api.sessionSend(1, "hi");
        const error: unknown = await call.catch((why: unknown) => why);
        expect(error).toBeInstanceOf(NotSent);
        expect(String(error)).toBe("Not sent: the Mac did not get this.");
        const [arriving] = one.mac.named;
        expect(arriving && one.mac.take("session_send", arriving).status).toBe(409);
        expect(one.mac.got).toEqual([]);
        // Pressed again on purpose, it is another press.
        one.mac.drops.clear();
        await one.api.sessionSend(1, "hi");
        expect(one.mac.got).toEqual(["session_send"]);
        expect(new Set(one.mac.named.map(({ key }) => key)).size).toBe(2);
    });

    it("is only got where what it answered is gone, a refusal or not, for who has to look", async () => {
        const one = await pressing();
        one.mac.cuts.add("session_interrupt").add("session_send").add("task_start");
        one.mac.answers.set("session_send", { status: 422, body: { error: "the agent is gone" } });
        one.mac.unsaid.push(() => one.mac.forgetAnswers());
        await expect(one.api.sessionInterrupt(1)).resolves.toBeUndefined();
        for (const press of [() => one.api.sessionSend(1, "hi"), () => start(one)]) {
            one.mac.unsaid.push(() => one.mac.forgetAnswers());
            await expect(press()).rejects.toBeInstanceOf(AnswerGone);
        }
    });

    it("stays unknown to another run of the Mac, for good", async () => {
        const one = await pressing();
        one.mac.cuts.add("session_send");
        one.mac.unsaid.push(() => {
            one.mac.run = "run-2";
        });
        const error: unknown = await one.api.sessionSend(1, "hi").catch((why: unknown) => why);
        expect(one.mac.questions).toHaveLength(2);
        expect(error).toBeInstanceOf(AnswerLost);
        expect((error as AnswerLost).ask).toBeUndefined();
    });

    it("is asked after again while no answer comes, or none is to be had now", async () => {
        const one = await pressing();
        one.mac.cuts.add("session_send");
        one.mac.unsaid.push("cut", 503);
        await expect(one.api.sessionSend(1, "hi")).resolves.toBeNull();
        expect(one.mac.questions).toHaveLength(3);
        expect(one.mac.got).toEqual(["session_send"]);
    });

    it("stays unknown where the Mac refuses the question", async () => {
        const one = await pressing();
        one.mac.cuts.add("session_send");
        one.mac.unsaid.push(404);
        await expect(one.api.sessionSend(1, "hi")).rejects.toBeInstanceOf(AnswerLost);
        await later();
        expect(one.mac.questions).toHaveLength(1);
    });

    it("is asked after once the Mac is back, which took it before it went", async () => {
        const one = await pressing({ limits: { ...SHORT, foundOut: 5000 } });
        one.mac.holds.add("session_send");
        const call = one.api.sessionSend(1, "hi");
        const told = soughtFor(one, call);
        await vi.waitFor(() => expect(one.mac.got).toHaveLength(1));
        await one.mac.stop();
        await vi.waitFor(() => expect(told).toHaveBeenCalled());
        await later();
        one.mac.answerHeld();
        await one.mac.start();
        await expect(call).resolves.toBeNull();
        expect(one.mac.got).toEqual(["session_send"]);
    });

    it("is asked after over a link that comes back only as its time is over", async () => {
        const one = await pressing({ limits: { ...SHORT, foundOut: 20, attempt: 1000 } });
        one.mac.cuts.add("session_send");
        one.mac.unsaid.push(() => void one.mac.stop());
        const call = one.api.sessionSend(1, "hi");
        const told = soughtFor(one, call);
        await vi.waitFor(() => expect(told).toHaveBeenCalled());
        await vi.waitFor(() => expect(one.now().up).toBe(false));
        await new Promise((done) => setTimeout(done, 60));
        await one.mac.start();
        await expect(call).resolves.toBeNull();
        expect(one.mac.got).toEqual(["session_send"]);
    });

    it("has a question held open for as long as the press runs", async () => {
        const one = await pressing({ limits: { ...SHORT, foundOut: 5000 } });
        one.mac.holds.add("session_send");
        const call = one.api.sessionSend(1, "hi");
        await vi.waitFor(() => expect(one.mac.got).toHaveLength(1));
        await one.mac.stop();
        await one.mac.start();
        await vi.waitFor(() => expect(one.mac.questions).toHaveLength(1));
        await later();
        await later();
        expect(one.mac.questions).toHaveLength(1);
        one.mac.answerHeld();
        await expect(call).resolves.toBeNull();
    });

    it("is not waited for longer than the limit, and can be asked after later", async () => {
        const one = await pressing({ limits: { ...SHORT, foundOut: 120 } });
        one.mac.holds.add("task_start");
        one.mac.answers.set("task_start", { status: 200, body: { session: 7 } });
        const call = pressed(start(one));
        await vi.waitFor(() => expect(one.mac.got).toHaveLength(1));
        await one.mac.stop();
        const error = await call.catch((why: unknown) => why as AnswerLost);
        expect(error).toBeInstanceOf(AnswerLost);
        const { ask } = error as AnswerLost;
        // As long again, and no longer.
        const second = await ask?.().catch((why: unknown) => why);
        expect(second).toBeInstanceOf(AnswerLost);
        one.mac.answerHeld();
        await one.mac.start();
        await expect((second as AnswerLost).ask?.()).resolves.toEqual({ session: 7 });
        expect(one.mac.got).toEqual(["task_start"]);
    });

    it("holds up nothing that runs in order after it", async () => {
        const one = await pressing();
        one.mac.cuts.add("session_interrupt");
        one.mac.unsaid.push(...Array.from({ length: 5 }, () => 503));
        const first = one.api.sessionInterrupt(1);
        const told = soughtFor(one, first);
        const second = one.api.sessionAllow(1, "r").then(() => one.mac.unsaid.length);
        // Released as if nobody asked, while the first is still being looked for.
        expect(await second).toBeGreaterThan(0);
        expect(told).toHaveBeenCalledTimes(1);
        await expect(first).resolves.toBeNull();
        expect(one.mac.got).toEqual(["session_interrupt", "session_allow"]);
    });

    it("sends nothing that waited behind it once it was given up, however it was found", async () => {
        const one = await pressing({ limits: { ...SHORT, foundOut: 5000 } });
        one.mac.mute = true;
        const first = pressed(one.api.sessionInterrupt(1));
        await vi.waitFor(() => expect(one.mac.got).toHaveLength(1));
        const second = pressed(one.api.sessionInterrupt(2));
        await expect(second).rejects.toBeInstanceOf(NotSent);
        one.mac.mute = false;
        await expect(first).resolves.toBeNull();
        await later();
        expect(one.mac.got).toEqual(["session_interrupt"]);
    });

    it("counts as under way until it is known, as a page loaded again would lose it", async () => {
        const one = await pressing();
        one.mac.cuts.add("session_send");
        one.mac.unsaid.push(503, 503);
        const order: string[] = [];
        const call = one.api.sessionSend(1, "hi").then(() => order.push("known"));
        await one.api.remote?.settled().then(() => order.push("settled"));
        await call;
        expect(order).toEqual(["known", "settled"]);
    });

    it("has its name in its headers alone, and nowhere it could be read", async () => {
        const one = await pressing();
        one.mac.cuts.add("task_start");
        one.mac.unsaid.push(404);
        const error: unknown = await start(one).catch((why: unknown) => why);
        const key = one.mac.named[0]?.key ?? "none";
        expect(key).toHaveLength(32);
        expect(one.mac.addresses.join()).not.toContain(key);
        expect(`${String(error)} ${JSON.stringify(error)} ${(error as Error).stack}`).not.toContain(
            key,
        );
    });

    it("is nothing an older Mac hears of: no name, no question, and as before", async () => {
        const one = await linked();
        one.mac.cuts.add("session_send");
        const call = one.api.sessionSend(1, "hi");
        const told = soughtFor(one, call);
        const error: unknown = await call.catch((why: unknown) => why);
        expect(error).toBeInstanceOf(AnswerLost);
        expect((error as AnswerLost).ask).toBeUndefined();
        await later();
        expect(told).not.toHaveBeenCalled();
        expect(one.mac.named).toEqual([
            { command: "session_send", key: undefined, run: undefined },
        ]);
        expect(one.mac.questions).toEqual([]);
        expect(one.mac.addresses).not.toContain("/api/press");
    });

    it("is only what was pressed: what reads or goes by itself has no name", async () => {
        const one = await pressing();
        await one.api.overview();
        await one.api.sessionMarkRead(1);
        expect(one.mac.named.map(({ key, run }) => [key, run])).toEqual([
            [undefined, undefined],
            [undefined, undefined],
        ]);
        one.mac.cuts.add("session_mark_read");
        await expect(one.api.sessionMarkRead(1)).rejects.toBeInstanceOf(AnswerLost);
        expect(one.mac.questions).toEqual([]);
    });

    it("is believed when the Mac refuses the press itself for its name", async () => {
        const one = await pressing();
        const refused = (press: string) => ({
            status: 409,
            body: { error: "In its words.", press },
        });
        const says = async (press: string, command = "task_start") => {
            one.mac.answers.set(command, refused(press));
            const call = command === "task_start" ? start(one) : one.api.sessionInterrupt(1);
            return call.then(
                (answer) => ({ answer }),
                (why: unknown) => why,
            );
        };
        expect(await says("void")).toBeInstanceOf(NotSent);
        expect(await says("answer_gone")).toBeInstanceOf(AnswerGone);
        expect(await says("answer_gone", "session_interrupt")).toEqual({ answer: undefined });
        const other = await says("another_run");
        expect(other).toBeInstanceOf(AnswerLost);
        expect((other as AnswerLost).ask).toBeUndefined();
        expect(await says("half_done")).toBeInstanceOf(AnswerLost);
        expect(await says("not_this")).toBeInstanceOf(AnswerLost);
        expect(one.mac.questions).toEqual([]);
    });
});

describe("a press whose browser is no longer the device it was", () => {
    /** A page whose Mac refuses its token once `revoked`, and pairs it anew. */
    async function revocable(limits: Partial<LinkLimits> = {}) {
        /** Whether it refuses the token, and whether a question gets no answer. */
        const mac = { revoked: false, silent: false };
        const questions: string[] = [];
        const one = await linked(
            { run: "run-1" },
            {
                limits: { ...SHORT, ...limits },
                fetch: async (url, init) => {
                    if (url === "/api/pair") {
                        mac.revoked = false;
                        return new Response(JSON.stringify({ token: "n3w" }));
                    }
                    if (url === "/api/press") {
                        questions.push(new Headers(init?.headers).get("Authorization") ?? "");
                        if (mac.silent) {
                            return new Promise((_, failed) =>
                                init?.signal?.addEventListener("abort", () => failed(new Error())),
                            );
                        }
                    }
                    if (mac.revoked) {
                        return new Response("{}", { status: 401 });
                    }
                    return fetch(`http://127.0.0.1:${macs.at(-1)?.port}${url}`, init);
                },
            },
        );
        /** The Mac's user takes the device's pairing away, which is found out, and pairs it again. */
        const pairedAnew = async () => {
            mac.revoked = true;
            await expect(one.api.overview()).rejects.toThrow();
            await one.api.remote?.pair("K7PQ3MWX", "Phone");
        };
        return { one, mac, questions, pairedAnew };
    }

    it("loses its pairing by the question as by anything else, and asks no more", async () => {
        const { one, mac, questions } = await revocable();
        one.mac.cuts.add("session_send");
        one.mac.unsaid.push(() => {
            mac.revoked = true;
        });
        const error: unknown = await one.api.sessionSend(1, "hi").catch((why: unknown) => why);
        expect(error).toBeInstanceOf(AnswerLost);
        expect((error as AnswerLost).ask).toBeUndefined();
        expect(one.api.remote?.paired()).toBe(false);
        await later();
        expect(questions).toHaveLength(2);
    });

    it("is not asked after as another device, whose presses the Mac knows none of", async () => {
        const { one, questions, pairedAnew } = await revocable();
        one.mac.cuts.add("task_start");
        one.mac.unsaid.push(...Array.from({ length: 100 }, () => 503));
        const call = pressed(start(one));
        const lost = (await call.catch((why: unknown) => why)) as AnswerLost;
        expect(lost.ask).toBeDefined();
        await pairedAnew();
        const before = questions.length;
        const again: unknown = await lost.ask?.().catch((why: unknown) => why);
        // The Mac would say "not done" of a press that was.
        expect(again).toBeInstanceOf(AnswerLost);
        expect((again as AnswerLost).ask).toBeUndefined();
        expect(questions).toHaveLength(before);
    });

    it.each([
        ["while the question is open", true],
        ["between two questions", false],
    ])("is given up where it is paired anew %s", async (_, silent) => {
        // The question outlasts the pairing, and the next one is far enough off.
        const { one, mac, questions, pairedAnew } = await revocable({ askAgain: 200 });
        mac.silent = silent;
        one.mac.cuts.add("task_start");
        one.mac.unsaid.push(503);
        const call = start(one).catch((why: unknown) => why);
        await vi.waitFor(() => expect(questions).toHaveLength(1));
        await later();
        mac.silent = false;
        await pairedAnew();
        const lost = await call;
        // By its new name the Mac would say "not done" of a press that was.
        expect(lost).toBeInstanceOf(AnswerLost);
        expect((lost as AnswerLost).ask).toBeUndefined();
        await new Promise((done) => setTimeout(done, 300));
        expect(questions).toEqual(["Bearer t0k"]);
    });
});

describe("a transport that finds out by itself what came of a press", () => {
    /**
     * A page over such a transport, which holds each named call until the test says how it ended,
     * as one does that goes on asking over links of its own. All else goes to the Mac.
     */
    async function findingOut(limits: Partial<LinkLimits> = {}) {
        const calls: { end: (response: Response | null) => void; signal: AbortSignal }[] = [];
        const { mac, ...page } = await linked(
            { run: "run-1" },
            {
                findsOut: true,
                limits: { ...SHORT, ...limits },
                fetch: (url, init) => {
                    const { signal } = init ?? {};
                    if (!(url.startsWith("/api/call/") && signal)) {
                        return fetch(`http://127.0.0.1:${macs.at(-1)?.port}${url}`, init);
                    }
                    expect(new Headers(init?.headers).get("Swarmed-Press")).toHaveLength(32);
                    return new Promise<Response>((done, failed) => {
                        const lost = () => failed(new TypeError("no answer"));
                        const end = (response: Response | null) =>
                            response === null ? lost() : done(response);
                        signal.addEventListener("abort", lost);
                        calls.push({ end, signal });
                    });
                },
            },
        );
        return { ...page, mac, calls };
    }
    const answer = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });

    it("is left to it as the link proves dead, while what waited behind is let go", async () => {
        const one = await findingOut({ foundOut: 5000 });
        const first = pressed(one.api.sessionInterrupt(1));
        const told = vi.fn();
        one.api.remote?.whenSought(first, told);
        const second = pressed(one.api.sessionInterrupt(2));
        await vi.waitFor(() => expect(one.calls).toHaveLength(1));
        expect(told).not.toHaveBeenCalled();
        one.mac.mute = true;
        await expect(second).rejects.toBeInstanceOf(NotSent);
        expect(told).toHaveBeenCalledTimes(1);
        expect(one.calls[0]?.signal.aborted).toBe(false);
        // What is pressed once the link is back goes out, with the first still open.
        one.mac.mute = false;
        await isUp(one);
        const third = one.api.sessionInterrupt(3);
        await vi.waitFor(() => expect(one.calls).toHaveLength(2));
        one.calls[1]?.end(answer(3));
        await expect(third).resolves.toBe(3);
        one.calls[0]?.end(answer(1));
        await expect(first).resolves.toBe(1);
        expect(one.mac.questions).toEqual([]);
    });

    it("is believed as the Mac is, by the same words", async () => {
        const one = await findingOut();
        const says = async (response: Response | null) => {
            const call = start(one).catch((why: unknown) => why);
            await vi.waitFor(() => expect(one.calls).toHaveLength(1));
            one.calls.pop()?.end(response);
            return call;
        };
        expect(await says(answer({ error: "No.", press: "void" }, 409))).toBeInstanceOf(NotSent);
        const gone = await says(answer({ error: "No.", press: "answer_gone" }, 409));
        expect(gone).toBeInstanceOf(AnswerGone);
        expect(await says(answer({ error: "no such task" }, 422))).toBe("no such task");
        expect(one.mac.questions).toEqual([]);
    });

    it("is asked nothing after a loss, but for what is asked after later", async () => {
        const one = await findingOut();
        const call = start(one).catch((why: unknown) => why);
        await vi.waitFor(() => expect(one.calls).toHaveLength(1));
        one.calls[0]?.end(null);
        const lost = await call;
        expect(lost).toBeInstanceOf(AnswerLost);
        await later();
        expect(one.mac.questions).toEqual([]);
        await expect((lost as AnswerLost).ask?.()).rejects.toBeInstanceOf(NotSent);
        expect(one.mac.questions).toHaveLength(1);
        expect(one.calls).toHaveLength(1);
    });

    it("is waited for twice as long as the page would ask, and no longer", async () => {
        const one = await findingOut({ foundOut: 150 });
        const call = pressed(one.api.sessionInterrupt(1));
        await vi.waitFor(() => expect(one.calls).toHaveLength(1));
        const since = new Promise<number>((done) =>
            one.api.remote?.whenSought(call, () => done(performance.now())),
        );
        one.mac.mute = true;
        const began = await since;
        await expect(call).rejects.toBeInstanceOf(AnswerLost);
        expect(performance.now() - began).toBeGreaterThan(290);
        expect(one.calls[0]?.signal.aborted).toBe(true);
    });
});
