import {
    AnswerLost,
    type Api,
    type LinkDown,
    LinkError,
    NotSent,
    ON_THE_MAC,
    type PhoneApp,
    type RemoteLink,
    type Unsubscribe,
} from "./client";
import {
    type Attempt,
    changes,
    type Host,
    LIMITS,
    LinkKeeper,
    type LinkLimits,
    type Overtaken,
    Standing,
} from "./linkStanding";
import {
    type Asks,
    afterRunning,
    type Came,
    cameOf,
    findOut,
    isPress,
    namedBy,
    newKey,
    PRESS_PATH,
    PRESS_REFUSED,
    type Press,
    PressRefused,
    refusalOf,
    refusedPress,
    type Says,
    Sought,
    settledBy,
    UNKNOWN,
} from "./presses";
import { commandsOver, type Invoke } from "./tauri";
import type { BrowserEvent, DeviceEvent, HookOutput, SessionEvent, TerminalOutput } from "./types";

// The window in a browser elsewhere, on the tailnet: `Api` over the Mac's own server
// (`swarmed-serve`), on the page's own origin.
//
// - `POST /api/pair {code, name}` redeems a one-time code shown on the Mac for a device token,
//   which this browser keeps in its origin's storage and sends as `Authorization: Bearer`
//   with every other request. Never a cookie: a cookie would reach every port of the host.
// - `GET /api` says what the Mac serves, each command with whether it runs in order, and the
//   port agents' documents come from (`views`). Terminals, the task's browser and its emulator
//   are among them only while the Mac serves them (`remote_shell`), which can change while the
//   window is open: the listing is read again with each link to the events made, and a change
//   is told to `RemoteLink.onOffersChanged`, which draws the window again. Its `ui`, the
//   fingerprint of the UI's files, is the page's own in the first listing the page reads: a later
//   one that names another, or none, is told to `RemoteLink.onUiChanged`, as the Mac has been
//   updated under the open page.
// - A view or an MCP app handed over (`view_put`, `app_put`) gets a random id, and its frame
//   loads `http://<this page's host>:<views>/<id>`: sandboxed into an origin of its own by the
//   Mac's headers, as in the app, so it never reaches this origin's storage, where the token is.
//   The address carries no token, and nothing here fetches from that port. So does the check come
//   from there that finds out whether this browser keeps them off the network (`view_rule`,
//   `viewRule.ts`). To a page in the phone app the Mac names no port but an address of its own
//   (`views_address`), at which the app hands a frame what it asked the Mac for. A Mac that names
//   neither keeps views and apps to itself, as what it does not serve.
// - `POST /api/call/<command>` runs a command with its arguments as `tauri.ts` sends them
//   (`commandsOver`), and answers with its result, or `{error}` whose words a call rejects
//   with, as Tauri does. A command the Mac does not serve is refused here, asking nothing, and
//   so is a call larger than the Mac takes at once (`max_body_bytes` in the listing): the Mac
//   would refuse it unread and cut the upload off, which a browser reports as a network error.
// - `GET /api/events` streams the Mac's events as lines of JSON, with a ping every 15 seconds:
//   sessions' events and hooks' output, and while the Mac serves them, what terminals print and
//   the browsers' and emulators' events, whose pictures it may drop for a slow link. A link
//   gone quiet for longer counts as dead; it is made again, a little later each time. Each link
//   made, the first too, has the listing read again, then the window read everything again
//   (`onEventsLagged`), as for events dropped: what was published before it, after the
//   window's first reads, would be missed otherwise. The Mac ends every link when what it
//   serves changes, so that this happens.
// - How that link stands (`RemoteLink.standing`) is `linkStanding.ts`'s: up, or down since the Mac
//   was last heard from. While it is lost, a call that changes something is refused (`NotSent`),
//   and one that waited its turn as the link was lost, or behind a call that was given up, is
//   dropped: nothing is ever sent late. One sent and not answered may be done all the same
//   (`AnswerLost`). What only reads is let through.
// - Such a call names the press it is (`presses.ts`), in the headers `Swarmed-Press`, a key made
//   for this call alone, and `Swarmed-Run`, the run of the Mac's Swarmed as the listing says it.
//   Once its answer is lost, `POST /api/press` with the same two headers asks what came of it, and
//   the call settles as the Mac says. It is never sent again. The asking holds up nothing that runs
//   in order: what waited behind the call goes on, or is dropped, as if nobody asked. A Mac that
//   names no run knows no presses: it gets no such header and no such question.
// - What this device knows of itself, whether it has a network and whether the page is in view, is
//   asked of `Transport` (`cause`, `onDoubt`) and nowhere else in the UI: the phone app brings its
//   own.
// - A token the Mac refuses, anywhere, is forgotten: the window asks to be paired again.
// - In the phone app there is no token (`Transport.storage` is `null`): the app holds the pairing, so
//   the page is paired from the start, and a 401 is a refusal like any other. Nor does the listing
//   say there which UI is newer. The page may come from files the app kept of an older one, and would
//   take the newer one for its own: the app says it (`Transport.onUiChanged`).

/** Where this browser keeps the device token the Mac gave it. */
export const TOKEN_KEY = "swarmed.device-token";

/** What a call says without a token: this browser has to be paired first. */
const NOT_PAIRED = "This browser is not paired with the Mac.";

/** What pairing says where there is none to do. */
const PAIRED_BY_ITSELF = "This page is paired with the Mac by the app it is shown in.";

/** What a call says when the Mac refused the token, as once the device was revoked. */
const PAIRING_LOST = "The Mac no longer knows this browser: pair it again.";

/** The longest wait between tries at the events. */
const LONGEST_WAIT = 30_000;

/** What a window elsewhere needs of the browser it runs in: tests hand in their own. */
export interface Transport {
    fetch(url: string, init?: RequestInit): Promise<Response>;
    /**
     * Where the device token is kept. `null` where `fetch` is paired by itself: then none is read,
     * sent or lost, and pairing is refused.
     */
    storage: Pick<Storage, "getItem" | "setItem" | "removeItem"> | null;
    /** The page's own host, as `location.hostname` says it: agents' documents load from it. */
    hostname: string;
    /** How long to wait before try `attempt` at the events, counted from 0 after each success. */
    retryIn?(attempt: number): number;
    /** How long the link waits for what, where not as `LIMITS` says. */
    limits?: Partial<LinkLimits>;
    /**
     * What this device knows by itself of why the Mac is out of reach, such as having no network;
     * `null` for nothing. Asked only once it is, unless this `holdsLink`.
     */
    cause?(): LinkDown | null;
    /**
     * Whether the link that `fetch` goes over is held here, as in the phone app, which knows at once
     * why it has none. A browser only knows of its network, without which a Mac still reaches itself.
     */
    holdsLink?: boolean;
    /**
     * The user pressed Try again while the link was down. It is for a link that is held here, which
     * else could not tell that from the tries the page makes by itself.
     */
    tryNow?(): void;
    /** Calls `listener` whenever the page comes back into view and the network changes. */
    onDoubt?(listener: () => void): Unsubscribe;
    /** Ends everything: no more tries at the events. */
    signal?: AbortSignal;
    /** Opens a link in a tab of this browser; without it, links are left to the Mac. */
    open?(url: string): void;
    /**
     * Whether `fetch` finds out by itself what came of a press whose answer was lost, by the
     * headers that name it (`presses.ts`), and answers with that, or rejects where it could not. One
     * the Mac got, and no longer knows whether it did or refused it, is answered as the Mac refuses
     * such a call (`PRESS_REFUSED`, `answer_gone`): it was got, and is not told as done.
     * The page then asks nothing by itself after such a loss, and leaves a press it no longer waits
     * for to `fetch`, for twice as long as it would ask itself. What was rejected can still be asked
     * after (`AnswerLost.ask`), as New does for a start until it is known: that goes out as any
     * request here, `POST /api/press` with the two headers, which `fetch` has to pass on and answer
     * as the Mac does. Asked after, a key the Mac did not get yet is void there, and so is the call
     * that `fetch` may still hold: it does nothing once it arrives.
     */
    findsOut?: boolean;
    /**
     * Calls `listener` once the page can be loaded with a newer UI than its own, at once where that
     * is known already. Where this is there, it alone says so, and what the listing names counts for
     * nothing.
     */
    onUiChanged?(listener: () => void): Unsubscribe;
    /** The phone app, where it is what the page is shown in (`RemoteLink.app`). */
    app?: PhoneApp;
}

/**
 * What the Mac serves: its version, each command with whether it runs in order, the port
 * agents' documents come from, or in the phone app the address, the most a call may hold, in bytes,
 * the fingerprint of the UI's files, and the run a press is meant for, each if it names one, as an
 * older Swarmed does not.
 */
interface Listing {
    version: string;
    commands: Map<string, boolean>;
    views: number | string | null;
    maxBody: number | null;
    ui: string | null;
    run: string | null;
}

/** A megabyte, as the Mac counts the most a call may hold. */
const MB = 1024 * 1024;

/** What hands over a document that a frame then loads: none where the Mac names no place for that. */
const TO_FRAMES = ["view_put", "app_put"];

/** Waits `ms` milliseconds. */
function sleep(ms: number): Promise<void> {
    return new Promise((done) => setTimeout(done, ms));
}

/**
 * How long no call may follow the last answered for the calls to count as settled: one thing the
 * user does can be several in a row, as a message whose images are kept as files first.
 */
const SETTLED_GAP = 100;

/** The calls under way, for `RemoteLink.settled`; the sample's link keeps its own. */
export class CallsUnderWay {
    private readonly underWay = new Set<Promise<unknown>>();
    /** How many were started, which tells whether one was meanwhile. */
    private started = 0;

    /** Makes `call`, under way until it is answered or fails. */
    run<T>(call: () => Promise<T>): Promise<T> {
        this.started += 1;
        const answer = call();
        this.underWay.add(answer);
        const over = () => void this.underWay.delete(answer);
        answer.then(over, over);
        return answer;
    }

    /**
     * Resolves once none is under way, none has followed for a moment, and `reached` has resolved
     * after that. One started meanwhile has all of it begin again: it would be cut off too.
     */
    async settled(reached: () => Promise<void> = async () => undefined): Promise<void> {
        let seen: number;
        do {
            seen = this.started;
            await Promise.allSettled(this.underWay);
            await sleep(SETTLED_GAP);
            await reached();
        } while (this.underWay.size > 0 || this.started !== seen);
    }
}

/** A little longer each try: one second, then twice that each time, at most half a minute. */
function backoff(attempt: number): number {
    return Math.min(LONGEST_WAIT, 1000 * 2 ** attempt);
}

/** Listens until stopped, which a window elsewhere hears nothing by. */
async function nothingHeard(): Promise<Unsubscribe> {
    return () => undefined;
}

/**
 * What a window elsewhere answers itself for what only the Mac's own window does, so that its
 * start stays quiet: nothing to dictate, no update, no link or window waiting, nothing chosen
 * from the Mac's disk; and what the Mac's own screen hears never comes. Saving a file of an
 * export is refused, as everything else the Mac does not serve is. Terminals, browsers and
 * emulators are heard over the events instead, while the Mac serves them.
 */
export const AWAY = {
    dictationAvailable: async () => false,
    dictationStop: async () => undefined,
    updateState: async () => ({ state: "unknown" }),
    linksWaiting: async () => [],
    sessionWindows: async () => [],
    pickFiles: async () => [],
    pickFolder: async () => null,
    pickSavePath: () => Promise.reject(ON_THE_MAC),
    configurationSaved: async () => undefined,
    onFilesDropped: nothingHeard,
    onUpdateState: nothingHeard,
    onNoticeOpened: nothingHeard,
    onLinkWaiting: nothingHeard,
    onDictation: nothingHeard,
    onPhonePairing: nothingHeard,
    onMenu: nothingHeard,
    onSessionWindowClosed: nothingHeard,
    onWindowCloseAsked: nothingHeard,
    onConfigurationSaved: nothingHeard,
} satisfies Partial<Api>;

/**
 * Splits what came of a stream so far into whole lines, keeping the end of a line not yet ended
 * for the next piece: a line can be split across pieces anywhere.
 */
export function takeLines(pending: string, piece: string): { lines: string[]; rest: string } {
    const all = `${pending}${piece}`.split("\n");
    const rest = all.pop() ?? "";
    return { lines: all.map((line) => line.trim()).filter((line) => line !== ""), rest };
}

/** The words of a refusal: the Mac's `{error}`, else its status. */
async function refusal(response: Response): Promise<string> {
    return refusalOf(await response.json().catch(() => null), statusSaid(response));
}

/** What is said of a refusal without words. */
function statusSaid({ status, statusText }: Response): string {
    return `The Mac answered ${status} ${statusText}`.trim();
}

/** What a call answers. Rejects with the Mac's words where it refuses. */
async function resultOf(response: Response): Promise<unknown> {
    if (!response.ok) {
        throw await refusal(response);
    }
    return response.json();
}

/** The same of a call that names its press, for which the Mac may have refused it. */
async function resultOfPress(response: Response): Promise<unknown> {
    if (response.status !== PRESS_REFUSED) {
        return resultOf(response);
    }
    // One cut short is no answer: the status alone does not say whether the press was done before.
    const body: unknown = await response.json();
    const came = refusedPress(body);
    throw came === null ? refusalOf(body, statusSaid(response)) : new PressRefused(came);
}

/** The Mac cannot tell now who asks, or is about to stop: it is to be asked again. */
const NOT_NOW = 503;

/** What the Mac says came of a press; `null` where it does not say it now. */
async function saidOfPress(response: Response): Promise<Came | null> {
    if (response.status === NOT_NOW) {
        return null;
    }
    const said = await response.text();
    return response.ok ? cameOf(parsed(said)) : UNKNOWN;
}

function parsed(text: string): unknown {
    try {
        return JSON.parse(text);
    } catch {
        return null;
    }
}

/** What `answer` settles as, or a rejection once `signal` is aborted. */
function unlessAborted<T>(answer: Promise<T>, signal: AbortSignal): Promise<T> {
    return new Promise((done, failed) => {
        const over = () => failed(new LinkError());
        signal.addEventListener("abort", over);
        answer.then(done, failed).finally(() => signal.removeEventListener("abort", over));
    });
}

/**
 * Where agents' documents come from, by what the listing says: a port, or `inApp` an address. The
 * address is the phone app's to serve, and leads nowhere in a browser. `null` for neither.
 */
function viewsOf(port: unknown, address: unknown, inApp: boolean): number | string | null {
    if (Number.isInteger(port) && Number(port) > 0 && Number(port) <= 65_535) {
        return Number(port);
    }
    return inApp && typeof address === "string" && address !== "" ? address : null;
}

/**
 * What the Mac says it serves, as `GET /api` answers a page that is `inApp` or in a browser. With no
 * place for agents' documents, handing one over is left to the Mac, as an address built without it
 * would load nothing.
 */
function listingOf(body: unknown, inApp: boolean): Listing {
    const said = body as {
        version?: unknown;
        commands?: { name: string; ordered: boolean }[];
        views?: unknown;
        views_address?: unknown;
        max_body_bytes?: unknown;
        ui?: unknown;
        run?: unknown;
    };
    const commands = new Map<string, boolean>();
    for (const command of said.commands ?? []) {
        commands.set(command.name, command.ordered);
    }
    const views = viewsOf(said.views, said.views_address, inApp);
    if (views === null) {
        for (const command of TO_FRAMES) {
            commands.delete(command);
        }
    }
    const most = said.max_body_bytes;
    const maxBody = Number.isInteger(most) && Number(most) >= 1 ? Number(most) : null;
    return {
        version: String(said.version ?? ""),
        commands,
        views,
        maxBody,
        ui: typeof said.ui === "string" ? said.ui : null,
        run: typeof said.run === "string" ? said.run : null,
    };
}

/** A size in words, as the Mac says the most it takes: "8 MB", "512 KB". */
function sizeSaid(bytes: number): string {
    const [size, unit] = bytes >= MB ? [bytes / MB, "MB"] : [bytes / 1024, "KB"];
    return `${Number(size.toFixed(1))} ${unit}`;
}

/** Why a call larger than the Mac takes at once, `most` bytes, is not sent. */
export function tooLargeSaid(most: number): string {
    return `That is more than the Mac takes at once: ${sizeSaid(most)}.`;
}

/** How many bytes `text` takes in UTF-8, as it is sent. */
function utf8Bytes(text: string): number {
    return new TextEncoder().encode(text).length;
}

/**
 * Whether `body` takes more than `most` bytes as sent, in UTF-8. Counted by `bytes` only when
 * it might: no UTF-16 unit takes more than 3 bytes, so a body at most a third of the limit long
 * fits uncounted, and a paste of megabytes is not encoded once more only to be measured.
 */
export function overLimit(body: string, most: number, bytes = utf8Bytes): boolean {
    return body.length * 3 > most && bytes(body) > most;
}

/** What a call with `args` sends, where the Mac takes `most` bytes at once. */
function bodyOf(args: Record<string, unknown> | undefined, most: number | null): string {
    const body = JSON.stringify(args ?? {});
    // The Mac would refuse it unread, and cut off the upload.
    if (most !== null && overLimit(body, most)) {
        throw tooLargeSaid(most);
    }
    return body;
}

/**
 * Where a frame loads the document the Mac handed out under `id`: this page's own host, on the
 * views port, with nothing else in the address, the token least of all. An IPv6 host is
 * bracketed, as an address needs it.
 */
export function viewsAddress(hostname: string, port: number, id: string): string {
    const bare = hostname.includes(":") && !hostname.startsWith("[");
    const host = bare ? `[${hostname}]` : hostname;
    return `http://${host}:${port}/${encodeURIComponent(id)}`;
}

/** The listeners of what the Mac's events say, by the key of the line that carries it. */
interface Heard {
    session: Set<(event: SessionEvent) => void>;
    hook: Set<(output: HookOutput) => void>;
    terminal: Set<(output: TerminalOutput) => void>;
    claude_terminal: Set<(output: TerminalOutput) => void>;
    browser: Set<(event: BrowserEvent) => void>;
    device: Set<(event: DeviceEvent) => void>;
    lagged: Set<() => void>;
}

/** The keys of the lines that carry something to hand on: all but `lagged` and the pings. */
const CARRIED = ["session", "hook", "terminal", "claude_terminal", "browser", "device"] as const;

/** Whether the Mac serves the same commands, each run in the same order, as said before. */
function sameCommands(before: Map<string, boolean>, now: Map<string, boolean>): boolean {
    return (
        before.size === now.size &&
        [...before].every(([command, ordered]) => now.get(command) === ordered)
    );
}

/** Why a change is not sent that waited behind a call the Mac never answered. */
const NOT_SENT_AFTER = "Not sent: the Mac did not answer what came before it.";

/** A call sent to the Mac that it has not answered yet, to be given up by `given`. */
class OpenCall {
    /** When it was sent, in milliseconds since 1970. */
    readonly sent = Date.now();
    private readonly limits = new Set<ReturnType<typeof setTimeout>>();

    constructor(
        /** Whether it may have changed something by then. */
        readonly change: boolean,
        private readonly given: AbortController,
    ) {}

    giveUp() {
        this.given.abort();
    }

    /** Gives it up unless it is answered within `ms` milliseconds. */
    within(ms: number) {
        if (ms === 0) {
            this.giveUp();
        } else {
            this.limits.add(setTimeout(() => this.giveUp(), ms));
        }
    }

    /** It is waited for no more. */
    over() {
        for (const limit of this.limits) {
            clearTimeout(limit);
        }
    }
}

/** Asks the Mac something, given up with the signal. */
type Ask = (signal: AbortSignal) => Promise<unknown>;

/** A call that goes out as a press. */
interface Going {
    request(signal: AbortSignal): Promise<Response>;
    /** Asks once it is the call's turn, and says how that ended. */
    inTurn(ask: Ask): Promise<unknown>;
    /** Aborted once the call is given up. */
    given: AbortSignal;
    /** To be told its name as it is sent, and once its answer was lost and that is looked for. */
    says: Says;
}

/** Whether a call failed by the Mac's own word, and not for want of an answer. */
function isMacsWord(error: unknown): boolean {
    return typeof error === "string" || error instanceof PressRefused;
}

/** The link to the Mac: the token, what it serves, the calls in order, and its events. */
class Link implements Host {
    private token: string | null;
    private listed: Promise<Listing> | null = null;
    private known: Listing | null = null;
    /**
     * The UI this page was loaded with, as the first listing it read named it: kept for the
     * page's life, pairing lost and won again included, since the page stays the same.
     */
    private ownUi: { named: string | null } | null = null;
    private uiChanged = false;
    private readonly calls = new CallsUnderWay();
    private readonly sought = new Sought();
    /** The last call that runs in order, which the next waits for. */
    private chain: Promise<void> = Promise.resolve();
    /** How many of those were given up. */
    private skipped = 0;
    private readonly pairedListeners = new Set<(paired: boolean) => void>();
    private readonly offersListeners = new Set<() => void>();
    private readonly uiListeners = new Set<() => void>();
    /** Those waiting for pairing, to go on with. */
    private waiting: (() => void)[] = [];
    /** Those waiting for the next link to the events (`reached`). */
    private readonly awaitingLink = new Set<() => void>();
    /** Their pauses before they ask the Mac again without one. */
    private readonly pauses = new Set<ReturnType<typeof setTimeout>>();
    /** The calls sent and not answered, to be given up once the Mac is out of reach. */
    private readonly open = new Set<OpenCall>();
    private readonly keeper: LinkKeeper;
    private readonly limits: LinkLimits;
    readonly heard: Heard = {
        session: new Set(),
        hook: new Set(),
        terminal: new Set(),
        claude_terminal: new Set(),
        browser: new Set(),
        device: new Set(),
        lagged: new Set(),
    };

    constructor(private readonly transport: Transport) {
        this.token = transport.storage?.getItem(TOKEN_KEY) ?? null;
        this.limits = { ...LIMITS, ...transport.limits };
        this.keeper = new LinkKeeper(
            this,
            new Standing(() => transport.cause?.() ?? null, transport.holdsLink),
            this.limits,
            transport.retryIn ?? backoff,
            transport.signal,
        );
        if (transport.app) {
            this.remote.app = transport.app;
        }
        const undoubted = transport.onDoubt?.(this.keeper.doubt);
        const unwatched = transport.onUiChanged?.(() => this.uiIsNewer());
        transport.signal?.addEventListener("abort", () => {
            this.endPauses();
            for (const call of this.open) {
                call.over();
            }
            undoubted?.();
            unwatched?.();
        });
    }

    readonly remote: RemoteLink = {
        paired: () => this.paired(),
        pair: (code, name) => this.pair(code, name),
        connect: async () => {
            await this.listing();
        },
        offers: (command) => this.known?.commands.has(command) ?? false,
        maxBody: () => this.known?.maxBody ?? null,
        onPaired: (listener) => {
            this.pairedListeners.add(listener);
            return () => this.pairedListeners.delete(listener);
        },
        onOffersChanged: (listener) => {
            this.offersListeners.add(listener);
            return () => this.offersListeners.delete(listener);
        },
        onUiChanged: (listener) => {
            if (this.uiChanged) {
                listener();
                return () => undefined;
            }
            this.uiListeners.add(listener);
            return () => this.uiListeners.delete(listener);
        },
        settled: () => this.calls.settled(() => this.reached()),
        standing: () => this.keeper.standing.now(),
        onStanding: (listener) => this.keeper.standing.on(listener),
        retry: () => {
            if (!this.keeper.standing.now().up) {
                this.transport.tryNow?.();
            }
            this.keeper.retry();
        },
        whenSought: (call, told) => this.sought.when(call, told),
        whenNamed: (call, told) => this.sought.whenNamed(call, told),
        askAfter: ({ command, key, run }) =>
            this.askingAfter(command, { key, run, token: this.token })(),
    };

    private async pair(code: string, name: string): Promise<void> {
        const { storage } = this.transport;
        if (storage === null) {
            throw PAIRED_BY_ITSELF;
        }
        const response = await this.fetched("/api/pair", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ code, name }),
        });
        if (!response.ok) {
            throw await refusal(response);
        }
        const { token } = (await response.json()) as { token: string };
        this.token = token;
        storage.setItem(TOKEN_KEY, token);
        this.listed = null;
        this.known = null;
        this.told(true);
    }

    /** Forgets a token the Mac refused: the window asks to be paired again. */
    private lose() {
        if (this.token === null) {
            return;
        }
        this.token = null;
        this.transport.storage?.removeItem(TOKEN_KEY);
        this.listed = null;
        this.known = null;
        this.endPauses();
        this.told(false);
    }

    private told(paired: boolean) {
        if (paired) {
            const waiting = this.waiting;
            this.waiting = [];
            for (const goOn of waiting) {
                goOn();
            }
        }
        for (const listener of this.pairedListeners) {
            listener(paired);
        }
    }

    /** The Mac's answer, a sign of life whatever it says. Without one it rejects as a `LinkError`. */
    private async fetched(path: string, init: RequestInit): Promise<Response> {
        let response: Response;
        try {
            response = await this.transport.fetch(path, init);
        } catch {
            // In whichever words this browser says it, which are not for the user.
            throw new LinkError();
        }
        this.keeper.standing.heard();
        return response;
    }

    /** Asks the Mac with the token, if there is one to send, forgetting it if the Mac refuses it. */
    private async request(path: string, init: RequestInit = {}): Promise<Response> {
        if (this.transport.storage === null) {
            return this.fetched(path, init);
        }
        if (this.token === null) {
            throw NOT_PAIRED;
        }
        const headers = { ...init.headers, Authorization: `Bearer ${this.token}` };
        const response = await this.fetched(path, { ...init, headers });
        if (response.status === 401) {
            this.lose();
            throw PAIRING_LOST;
        }
        return response;
    }

    /**
     * What `ask` makes of the Mac's answer, unless it is given up meanwhile (`giveUp`), which has
     * the signal it gets aborted. Rejects with the Mac's words where it refuses. Where no answer
     * came, a `change` may be done all the same, which is another thing to say than that something
     * could not be read.
     */
    private async answered<T>(
        change: boolean,
        ask: (signal: AbortSignal) => Promise<T>,
        given = new AbortController(),
    ): Promise<T> {
        const call = new OpenCall(change, given);
        this.open.add(call);
        try {
            return await ask(given.signal);
        } catch (error) {
            if (isMacsWord(error)) {
                throw error;
            }
            if (!given.signal.aborted) {
                this.keeper.callFailed();
            }
            throw change ? new AnswerLost() : new LinkError();
        } finally {
            call.over();
            this.open.delete(call);
        }
    }

    giveUp(when = Number.POSITIVE_INFINITY) {
        for (const call of this.open) {
            if (call.sent < when) {
                call.giveUp();
            }
        }
    }

    overtaken(when: number, limits: Overtaken) {
        for (const call of this.open) {
            if (call.sent <= when) {
                call.within(call.change ? limits.changes : limits.reads);
            }
        }
    }

    /** What the Mac serves, read once for as long as the token holds. */
    listing(): Promise<Listing> {
        this.listed ??= this.readListing(new AbortController());
        return this.listed;
    }

    /**
     * Reads what the Mac serves again, as each link to its events is made: it may have changed
     * while there was none, and the Mac ends every link when it does. Given up with `link`.
     */
    private async listAgain(link: Attempt): Promise<void> {
        const given = new AbortController();
        link.signal.addEventListener("abort", () => given.abort());
        this.listed = this.readListing(given);
        try {
            await this.listed;
        } catch {
            // Read again by the next call or link; a token refused has lost pairing meanwhile.
        }
    }

    /**
     * Reads what the Mac serves, and tells `onOffersChanged` when its commands are no longer
     * those read before, however it came to be read again: after a link, or by the next call
     * once reading it after a link failed. Nothing is told of the first read since pairing. One
     * read by a call is given up with the calls, which all wait for it.
     */
    private async readListing(given: AbortController): Promise<Listing> {
        try {
            const asked = (signal: AbortSignal) => this.request("/api", { signal }).then(resultOf);
            const listing = listingOf(await this.answered(false, asked, given), this.inApp);
            const before = this.known;
            this.known = listing;
            if (!this.transport.onUiChanged) {
                this.uiSaid(listing.ui);
            }
            if (before !== null && !sameCommands(before.commands, listing.commands)) {
                for (const listener of this.offersListeners) {
                    listener();
                }
            }
            return listing;
        } catch (error) {
            // Read again next time: the Mac may be back by then.
            this.listed = null;
            throw error;
        }
    }

    /**
     * Resolves once the Mac has just answered: asked now, and where it does not answer, again
     * after a pause, a little longer each time, or as soon as a link to its events is made. With
     * pairing lost there is neither, and nothing is asked. A question still open as a link is made
     * is given up, as one asked before the network changed can stay open for minutes.
     */
    private async reached(): Promise<void> {
        const retryIn = this.transport.retryIn ?? backoff;
        let attempt = 0;
        while (!(await this.answersNow(retryIn(attempt)))) {
            attempt += 1;
        }
    }

    /**
     * Whether the Mac answers, asked once. If not, says so only when it is time to ask again: a
     * link was made since the question, or `pause` milliseconds have passed after it.
     */
    private async answersNow(pause: number): Promise<boolean> {
        const linked = new AbortController();
        const onLink = () => linked.abort();
        this.awaitingLink.add(onLink);
        const answered = await this.answers(linked.signal);
        if (!(answered || linked.signal.aborted)) {
            await new Promise<void>((goOn) => {
                linked.signal.addEventListener("abort", () => goOn());
                this.pauseThen(pause, goOn);
            });
        }
        this.awaitingLink.delete(onLink);
        return answered;
    }

    /** Calls `goOn` in `ms` milliseconds, unless a link is made first or there is no Mac to ask. */
    private pauseThen(ms: number, goOn: () => void) {
        if (!this.paired() || this.transport.signal?.aborted) {
            return;
        }
        const timer = setTimeout(() => {
            this.pauses.delete(timer);
            goOn();
        }, ms);
        this.pauses.add(timer);
    }

    private endPauses() {
        for (const timer of this.pauses) {
            clearTimeout(timer);
        }
        this.pauses.clear();
    }

    /** Has those who wait for the Mac ask it at once: a link to its events was made. */
    private linkMade() {
        this.endPauses();
        for (const goOn of this.awaitingLink) {
            goOn();
        }
    }

    /**
     * Whether the Mac answers. Asked apart from `listing`, which every call waits for: one that
     * hangs must hold up none of them.
     */
    async answers(signal: AbortSignal): Promise<boolean> {
        try {
            const response = await this.request("/api", { signal });
            await response.text();
            return response.ok;
        } catch {
            return false;
        }
    }

    /** Takes the UI a listing names: the page's own from the first, else told once it differs. */
    private uiSaid(named: string | null) {
        this.ownUi ??= { named };
        if (this.ownUi.named !== named) {
            this.uiIsNewer();
        }
    }

    private uiIsNewer() {
        if (this.uiChanged) {
            return;
        }
        this.uiChanged = true;
        for (const listener of this.uiListeners) {
            listener();
        }
        this.uiListeners.clear();
    }

    /** Whether the page is in the phone app. */
    private get inApp(): boolean {
        return this.transport.app !== undefined;
    }

    /** Where a frame loads the document the Mac handed out under `id`. */
    readonly address = async (id: string): Promise<string> => {
        const { views } = await this.listing();
        if (views === null) {
            throw ON_THE_MAC;
        }
        return typeof views === "string"
            ? `${views}/${encodeURIComponent(id)}`
            : viewsAddress(this.transport.hostname, views, id);
    };

    readonly invoke: Invoke = <T>(command: string, args?: Record<string, unknown>) =>
        this.sought.run((sought, named) =>
            this.calls.run(() => this.invoked<T>(command, args, { sought, named })),
        );

    /**
     * Runs `command`. What changes something goes out only if the link was not lost since it was
     * asked for: looked at last just before it is sent, as it may have waited for what the Mac
     * serves, or behind another call, while the user saw that nothing could be done. Nor does it
     * go out after one that was given up, which it may have waited for just as long. What it says
     * of itself goes by `says`: its name right before it is sent, and later that its answer was lost
     * and it is being found out what came of it.
     */
    private async invoked<T>(
        command: string,
        args: Record<string, unknown> | undefined,
        says: Says,
    ): Promise<T> {
        const change = changes(command);
        const { standing } = this.keeper;
        const mayGo = standing.press();
        const looked = (skipped: boolean) => {
            if (change && (skipped || !mayGo())) {
                throw new NotSent(skipped && standing.now().up ? NOT_SENT_AFTER : undefined);
            }
        };
        looked(false);
        const { commands, maxBody, run } = await this.listing().catch((error: unknown) => {
            throw change && error instanceof LinkError ? new NotSent() : error;
        });
        const ordered = commands.get(command);
        if (ordered === undefined) {
            throw ON_THE_MAC;
        }
        const body = bodyOf(args, maxBody);
        const press = this.pressOf(command, run);
        const headers = { "Content-Type": "application/json", ...namedBy(press) };
        const request = (signal: AbortSignal) =>
            this.request(`/api/call/${command}`, { method: "POST", headers, body, signal });
        const given = new AbortController();
        const inTurn = (ask: Ask) => {
            const sent = async (skipped: boolean) => {
                looked(skipped);
                return this.answered(change, ask, given);
            };
            return ordered ? this.inOrder(sent, given.signal) : sent(false);
        };
        const answer = press
            ? this.pressed(command, press, { request, inTurn, given: given.signal, says })
            : inTurn((signal) => request(signal).then(resultOf));
        return (await answer) as T;
    }

    /** The name of a call of `command`, if it is a press and the Mac remembers those. */
    private pressOf(command: string, run: string | null): Press | null {
        const { token } = this;
        const named = run !== null && this.paired() && isPress(command);
        return named ? { key: newKey(), run, token } : null;
    }

    /**
     * What a call of `command` answers that goes out as `press`, or, where that was lost, what came
     * of it by the Mac's word. That is found out apart from the turn the call had, so that what
     * runs in order after it waits for none of it.
     */
    private async pressed(command: string, press: Press, going: Going): Promise<unknown> {
        const ask: Ask = (signal) => {
            going.says.named({ command, key: press.key, run: press.run });
            return going.request(signal).then(resultOfPress);
        };
        const { findsOut } = this.transport;
        try {
            return await (findsOut ? this.leftOpen(ask, going) : going.inTurn(ask));
        } catch (error) {
            if (error instanceof PressRefused) {
                return settledBy(command, error.came);
            }
            if (!(error instanceof AnswerLost)) {
                throw error;
            }
        }
        if (findsOut) {
            throw new AnswerLost(this.askingAfter(command, press));
        }
        going.says.sought();
        return this.settledAfter(command, press);
    }

    /**
     * What `ask` answers over a transport that finds out by itself (`Transport.findsOut`). Given up
     * with a dead link, such a call only lets go of its turn, and is still waited for.
     */
    private async leftOpen(ask: Ask, { inTurn, given, says }: Going): Promise<unknown> {
        const own = new AbortController();
        const sent: { answer?: Promise<unknown> } = {};
        try {
            return await inTurn((signal) => {
                sent.answer = ask(own.signal);
                return unlessAborted(sent.answer, signal);
            });
        } catch (error) {
            if (!(sent.answer && given.aborted && error instanceof AnswerLost)) {
                throw error;
            }
        }
        says.sought();
        const { foundOut, askAgain } = this.limits;
        const stop = afterRunning(2 * foundOut, askAgain, () => own.abort());
        try {
            return await unlessAborted(sent.answer, own.signal);
        } catch (error) {
            throw isMacsWord(error) ? error : new AnswerLost();
        } finally {
            stop();
        }
    }

    /** What a call of `command` settles as, once the Mac was asked what came of `press`. */
    private async settledAfter(command: string, press: Press): Promise<unknown> {
        const came = await this.cameOf(press);
        const later = came === null ? this.askingAfter(command, press) : undefined;
        return settledBy(command, came ?? UNKNOWN, later);
    }

    /** `AnswerLost.ask`: asks anew, as a call of its own. */
    private askingAfter(command: string, press: Press): () => Promise<unknown> {
        return () => this.calls.run(() => this.settledAfter(command, press));
    }

    /** What came of `press`; `null` where the Mac did not say it in time, and may later. */
    private async cameOf(press: Press): Promise<Came | null> {
        const { signal } = this.transport;
        if (this.token !== press.token || signal?.aborted) {
            return UNKNOWN;
        }
        const ended = new AbortController();
        const end = () => ended.abort();
        // Paired anew, this browser is another device to the Mac, which knows none of its presses.
        const stop = this.remote.onPaired(end);
        signal?.addEventListener("abort", end);
        const asks: Asks = {
            isUp: () => this.keeper.standing.now().up,
            untilUp: (over) => this.untilUp(over),
            ask: (over) => this.askedAfter(press, over),
            limits: this.limits,
        };
        try {
            return await findOut(asks, ended.signal);
        } finally {
            stop();
            signal?.removeEventListener("abort", end);
        }
    }

    private untilUp(over: AbortSignal): Promise<void> {
        const { standing } = this.keeper;
        return new Promise((goOn) => {
            const looked = () => {
                if (over.aborted || standing.now().up) {
                    stop();
                    over.removeEventListener("abort", looked);
                    goOn();
                }
            };
            const stop = standing.on(looked);
            over.addEventListener("abort", looked);
            looked();
        });
    }

    /**
     * What the Mac says of `press`, asked once. The question changes nothing, so it is given up as
     * what only reads is, and may be asked again: `null`.
     */
    private async askedAfter(press: Press, over: AbortSignal): Promise<Came | null> {
        const given = new AbortController();
        over.addEventListener("abort", () => given.abort());
        const init = { method: "POST", headers: namedBy(press) };
        const ask = (signal: AbortSignal) =>
            this.request(PRESS_PATH, { ...init, signal }).then(saidOfPress);
        try {
            return await this.answered(false, ask, given);
        } catch (error) {
            return error instanceof LinkError ? null : UNKNOWN;
        }
    }

    /**
     * Runs `call` once the one before it in order has answered or failed, and says to it whether
     * one it waited for was given up instead. `given` tells whether `call` itself was. After one
     * that failed the next waits until it is known whether the Mac is still there.
     */
    private inOrder(
        call: (skipped: boolean) => Promise<unknown>,
        given: AbortSignal,
    ): Promise<unknown> {
        const { skipped } = this;
        const answer = this.chain.then(() => call(this.skipped !== skipped));
        this.chain = answer.then(
            () => undefined,
            () => {
                if (given.aborted) {
                    this.skipped += 1;
                }
                return this.keeper.looked();
            },
        );
        return answer;
    }

    /** Adds a listener of the events, starting to follow them with the first. */
    listen<T>(listeners: Set<T>, listener: T): Promise<Unsubscribe> {
        listeners.add(listener);
        void this.keeper.follow();
        return Promise.resolve(() => void listeners.delete(listener));
    }

    paired(): boolean {
        return this.transport.storage === null || this.token !== null;
    }

    untilPaired(): Promise<void> {
        return new Promise((goOn) => this.waiting.push(goOn));
    }

    /**
     * One link to the events, until it ends, fails or is given up. Each link made reads what the
     * Mac serves again, then tells the window to read everything again, for what was published
     * before it: between the window's first reads and the first link, or while the link was down.
     */
    async stream(link: Attempt): Promise<void> {
        try {
            const response = await this.request("/api/events", { signal: link.signal });
            link.answered = true;
            if (!(response.ok && response.body)) {
                return;
            }
            this.linkMade();
            await this.listAgain(link);
            if (link.signal.aborted) {
                return;
            }
            this.keeper.made(link);
            this.said({ lagged: true });
            await this.read(response.body, () => this.keeper.alive(link));
        } catch {
            // Made again by the keeper, or not at all once paired no more.
        }
    }

    /** Reads the events' lines as they come, each piece telling `heardFrom` the link is alive. */
    private async read(body: ReadableStream<Uint8Array>, heardFrom: () => void): Promise<void> {
        const reader = body.getReader();
        const decoder = new TextDecoder();
        let rest = "";
        for (;;) {
            const { done, value } = await reader.read();
            if (done) {
                return;
            }
            heardFrom();
            const taken = takeLines(rest, decoder.decode(value, { stream: true }));
            rest = taken.rest;
            for (const line of taken.lines) {
                this.heardLine(line);
            }
        }
    }

    private heardLine(line: string) {
        try {
            this.said(JSON.parse(line));
        } catch {
            // A line cut short by a link that failed: what it said is read again with the rest.
        }
    }

    /** Hands what one line of the events says to those who listen for it. */
    private said(message: unknown) {
        if (typeof message !== "object" || message === null) {
            return;
        }
        if ("lagged" in message) {
            for (const listener of this.heard.lagged) {
                listener();
            }
            return;
        }
        const key = CARRIED.find((carried) => carried in message);
        if (key === undefined) {
            return;
        }
        const carried: unknown = (message as Record<string, unknown>)[key];
        for (const listener of this.heard[key] as Set<(carried: unknown) => void>) {
            listener(carried);
        }
    }
}

/** The links opened, as the Mac opens them (`open.rs`): web and mail, nothing else. */
const LINK_SCHEMES = ["http://", "https://", "mailto:"];

/**
 * Opens a link from a conversation in a tab of this browser, as the Mac opens one in its default
 * browser: the reader is here, not there. Only a web or mail link, as on the Mac.
 */
export function openHere(transport: Pick<Transport, "open">, url: string): Promise<void> {
    const link = url.trim();
    const known = LINK_SCHEMES.some(
        (scheme) => link.slice(0, scheme.length).toLowerCase() === scheme,
    );
    if (!known) {
        return Promise.reject(`Could not open ${link}: only web and mail links are opened.`);
    }
    if (transport.open === undefined) {
        return Promise.reject(ON_THE_MAC);
    }
    transport.open(link);
    return Promise.resolve();
}

/** `Api` over the Mac's server, from a browser elsewhere, by `transport`. */
export function createHttpApi(transport: Transport): Api {
    const link = new Link(transport);
    return {
        ...commandsOver(link.invoke, { view: link.address, app: link.address }),
        ...AWAY,
        version: async () => (await link.listing()).version,
        onSessionEvent: (listener) => link.listen(link.heard.session, listener),
        onHookOutput: (listener) => link.listen(link.heard.hook, listener),
        onEventsLagged: (listener) => link.listen(link.heard.lagged, listener),
        onTerminalOutput: (listener) => link.listen(link.heard.terminal, listener),
        onClaudeTerminalOutput: (listener) => link.listen(link.heard.claude_terminal, listener),
        onBrowserEvent: (listener) => link.listen(link.heard.browser, listener),
        onDeviceEvent: (listener) => link.listen(link.heard.device, listener),
        openLink: (url) => openHere(transport, url),
        remote: link.remote,
    };
}

/** What this browser lends a window elsewhere: its `fetch`, its origin's storage, its host. */
export function browserTransport(): Transport {
    return {
        fetch: (url, init) => fetch(url, init),
        storage: window.localStorage,
        hostname: window.location.hostname,
        // A tab of its own, which learns nothing of this one.
        open: (url) => void window.open(url, "_blank", "noopener,noreferrer"),
        cause: () => (window.navigator.onLine ? null : "offline"),
        onDoubt: (listener) => {
            const looked = () => {
                if (document.visibilityState === "visible") {
                    listener();
                }
            };
            document.addEventListener("visibilitychange", looked);
            window.addEventListener("online", listener);
            window.addEventListener("offline", listener);
            return () => {
                document.removeEventListener("visibilitychange", looked);
                window.removeEventListener("online", listener);
                window.removeEventListener("offline", listener);
            };
        },
    };
}
