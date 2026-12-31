import {
    type AppSays,
    cut,
    type PageSays,
    readApp,
    SPOKEN,
    type Unread,
    written,
} from "./bridgeMessages";
import { SharesOfApp } from "./bridgeShares";
import type { AppLook, AppOffer, LinkCause, LinkDown, PhoneApp, Unsubscribe } from "./client";
import type { Transport } from "./http";
import { PRESS_HEADER } from "./presses";

// The page in the phone app: a `Transport` (`http.ts`) that reaches the host through the app around
// the page, and what the app and the page say to each other beside that (`RemoteLink.app`). The page
// has no network of its own there, and no token: the app holds the pairing and the link. What is
// said, message by message, is `bridgeMessages.ts`'s.
//
// - The page says `hello`, and nothing else until the app has answered it with a protocol number
//   that the page speaks. What was asked meanwhile waits for that. With no such number every ask
//   fails and nothing more is said: the app then shows a screen of its own over the page.
// - An answer's body is a stream that asks for a piece only as someone reads (`highWaterMark` 0),
//   and `took` goes out as the reader gets one. So a page that falls behind holds the app back, the
//   app no longer takes the host's events, and the host drops some and says so (`lagged`), as for
//   any slow link. Nothing piles up in between.
// - Nobody reads on in an answer that was given up, or that broke off. Its pieces are taken at once,
//   those that still come too: the app would else hold the rest for good.
// - A press is never stopped. Once it was sent the page only lets go of it, and the app sees it to
//   its end and finds out what came of it (`Transport.findsOut`). The question after a press has the
//   same headers and changes nothing, so it is stopped as any other ask is.
// - What cannot be read breaks nothing but the ask it is about, which fails (`readApp`). The app does
//   not know of that and would go on, with the events for as long as its link lasts. So it is told
//   to stop, unless it is a press.
// - Which UI is newer is the app's word alone. It names the UI this page was loaded from, which may
//   be an older one that it kept, and says `ui` once it has all of a newer one. That is kept for who
//   listens later, and needs no timer: those of a page in the background stand still.
// - `newer` goes out once: what this page could do with a newer app, for the app to tell its user.
// - `try` goes out with each press on Try again while the link is down, also where the page leaves a
//   try of its own alone (`LinkKeeper.retry`), and never by itself. The app may wait half a minute
//   for its next try, and asks for the events, which the page makes by itself, do not cut that short.
// - `look` goes out only where it is another than the app has, so that a page which draws the look it
//   was given says nothing.
// - The page is told of a press right before it goes out (`PhoneApp.onPress`), to say first what it
//   has not said of its drafts: the app holds a press until its disk has all that was said before.
// - A field for photos is announced to an app that shows views (`choosing`), and opened with the word
//   that comes back (`choose`). Somebody else's HTML is in the page there, and could ask for files too:
//   by the word, which no frame can read, the app knows the page's own field. It goes from the message
//   into the field and is kept nowhere. A browser opens a field only for a while after the press, so
//   the word is not waited for long. The app answers each `choosing` once and in order, which is how
//   the page tells the word of this press from that of one before.
// - Which document did not come into its frame only the app knows (`view-failed`): to the page a frame
//   that was refused one has loaded like any other.
// - A notice is pressed before there is a page to show its session, as the press may start the app. So
//   the last `open` is kept for who listens later, as `ui` is, and told once. When `waiting` goes out,
//   and what an `open` does, is `phone/notices.ts`'s.
// - What other apps shared has a part of its own (`bridgeShares.ts`). That the page knows of it goes
//   out right after `newer`, before the first `layers`: by then the app takes a page for one that does not.

/** The app's end of the bridge, as Android puts it into the page. */
export interface AppPort {
    postMessage(message: string): void;
    onmessage: ((event: { data: unknown }) => void) | null;
}

/** What the bridge needs of the browser the page is in. */
export interface PageAround {
    /** The page's own host, as `location.hostname` says it. */
    hostname: string;
    /** Loads what the app has for the page alone, at an address of the page's own. */
    load(address: string): Promise<Response>;
    /** Opens a link outside the page. The app sees to it, by what the browser tells it. */
    open(url: string): void;
    /** Calls `listener` whenever the page comes back into view. */
    onShown(listener: () => void): Unsubscribe;
}

/**
 * What each offer of the app brings the user, for an app that does not have it yet: a few words. Not
 * the look, which is no thing to do with the app: only the page's first moments are another without.
 * Nor its own screen, which every app shows when it has to: only the way there from the page is new.
 *
 * The app shows `MOST_BRINGS` of them, so one that has none is not told of the last here. Each is of
 * at most 48 letters, digits, spaces and `' ’ , - ( ) &`, and one with any other sign is left out
 * (`page/PlainLines.kt`): so none can be an address.
 */
const BRINGS: Partial<Record<AppOffer, string>> = {
    views: "Agents' views and MCP apps",
    photos: "Photos in a message",
    drafts: "Unsent text that stays when Android ends the app",
    notices: "Notices on a locked phone",
    share: "Sharing from other apps",
};

const MOST_BRINGS = 4;

/** How long the app has to give the word for a field for photos, in milliseconds. */
export const CHOOSE_WITHIN = 1000;

/** The statuses that come without a body, with which a `Response` takes none. */
const WITHOUT_BODY: ReadonlySet<number> = new Set([204, 205, 304]);

/** Opens a field for photos that carries `word`, or none. */
type OpensField = (word: string | null) => void;

type Said<Type extends AppSays["type"]> = Extract<AppSays, { type: Type }>;

/** Why an ask fails. Never for the user: the link says it in words of its own. */
function noAnswer(): Error {
    return new TypeError("The app has no answer from the host.");
}

function tellAll(listeners: ReadonlySet<() => void>) {
    for (const listener of listeners) {
        listener();
    }
}

/** Adds a listener, and returns what takes it out again. */
function added<Listener>(listeners: Set<Listener>, listener: Listener): Unsubscribe {
    listeners.add(listener);
    return () => void listeners.delete(listener);
}

/** What becomes of an answer's pieces, for the ask they are of. */
interface Reading {
    /** One piece is taken: by the reader, or because there is none any more. */
    took(): void;
    /** The reader has it all. */
    done(): void;
    /** The reader wants no more of it. */
    left(): void;
}

/** The pieces of an answer's body, each kept until its reader asks for it. */
class Pieces {
    readonly body: ReadableStream<Uint8Array>;
    private readonly kept: Said<"piece">[] = [];
    private wanted = false;
    private to: ReadableStreamDefaultController<Uint8Array> | null = null;

    constructor(private readonly reading: Reading) {
        this.body = new ReadableStream<Uint8Array>(
            {
                start: (to) => {
                    this.to = to;
                },
                pull: () => {
                    this.wanted = true;
                    this.hand();
                },
                cancel: () => reading.left(),
            },
            { highWaterMark: 0 },
        );
    }

    add(piece: Said<"piece">) {
        this.kept.push(piece);
        this.hand();
    }

    /** Gives the reader that waits for one the next piece, if it is there. */
    private hand() {
        const piece = this.wanted ? this.kept.shift() : undefined;
        if (piece === undefined) {
            return;
        }
        this.wanted = false;
        this.reading.took();
        this.to?.enqueue(new TextEncoder().encode(piece.text));
        if (piece.last) {
            this.to?.close();
            this.reading.done();
        }
    }

    /** Has a reader fail that is still at it. */
    breakOff(why: unknown) {
        this.to?.error(why);
    }

    /** Takes what nobody reads any more. */
    drop() {
        for (const _ of this.kept.splice(0)) {
            this.reading.took();
        }
    }
}

/**
 * Where the body of an answer comes from; `null` for one without. Nothing else knows that it comes
 * in pieces over the bridge.
 */
function bodyOf({ status }: Said<"answer">, pieces: Pieces): ReadableStream<Uint8Array> | null {
    return WITHOUT_BODY.has(status) ? null : pieces.body;
}

/** What an ask does to the bridge it goes over. */
interface Carrier {
    say(says: PageSays): void;
    /** The ask is over: nothing of it is waited for. Says whether it had been sent. */
    over(ask: Ask): boolean;
}

/** How a `fetch` settles. */
interface Settles {
    done(response: Response): void;
    failed(why: unknown): void;
}

/** One ask of the page's, from `fetch` to the end of its answer's body. */
class Ask {
    private readonly pieces: Pieces;
    private readonly headers: Record<string, string>;
    private answered = false;

    constructor(
        readonly id: number,
        private readonly path: string,
        private readonly init: RequestInit,
        private readonly carrier: Carrier,
        private readonly settles: Settles,
    ) {
        this.headers = Object.fromEntries(new Headers(init.headers));
        this.pieces = new Pieces({
            took: () => carrier.say({ type: "took", id, pieces: 1 }),
            done: () => void this.over(),
            left: () => this.letGo(),
        });
        init.signal?.addEventListener("abort", this.givenUp);
    }

    /** Whether it is a press, by its name, and not the question what came of one. */
    get isPress(): boolean {
        return this.path.startsWith("/api/call/") && PRESS_HEADER.toLowerCase() in this.headers;
    }

    send() {
        const { id, path, headers, init } = this;
        const pieces = cut(typeof init.body === "string" ? init.body : "");
        const method = init.method ?? "GET";
        this.carrier.say({ type: "ask", id, method, path, headers, pieces: pieces.length });
        for (const [at, text] of pieces.entries()) {
            this.carrier.say({ type: "piece", id, text, last: at === pieces.length - 1 });
        }
    }

    /** Its head is here. One with a status or a header that no `Response` takes is no answer. */
    answer(head: Said<"answer">) {
        if (this.answered) {
            return;
        }
        this.answered = true;
        try {
            const body = bodyOf(head, this.pieces);
            this.settles.done(new Response(body, { status: head.status, headers: head.headers }));
            if (body === null) {
                this.over();
            }
        } catch {
            this.unread();
        }
    }

    piece(piece: Said<"piece">) {
        this.pieces.add(piece);
    }

    /** No answer comes, or no more of it. */
    fail() {
        this.breakOff(noAnswer());
        this.over();
    }

    /** What the app said of it cannot be read, which only the page knows. */
    unread() {
        this.breakOff(noAnswer());
        this.letGo();
    }

    private readonly givenUp = () => {
        this.breakOff(this.init.signal?.reason);
        this.letGo();
    };

    /** Has whoever waits for it fail, for its head or for the rest of its body. */
    private breakOff(why: unknown) {
        this.settles.failed(why);
        this.pieces.breakOff(why);
    }

    /** Nobody waits for it any more, which the app is told of all but a press. */
    private letGo() {
        if (this.over() && !this.isPress) {
            this.carrier.say({ type: "stop", id: this.id });
        }
    }

    private over(): boolean {
        this.init.signal?.removeEventListener("abort", this.givenUp);
        this.pieces.drop();
        return this.carrier.over(this);
    }
}

/** How the app's link to the host stands, as it said it. */
type AppStanding = Said<"standing">;

function causeOf(standing: AppStanding | null): LinkCause | null {
    return standing === null || standing.up ? null : standing.cause;
}

/** The page's end of the bridge: what was said, what is asked, and who listens. */
class Bridge implements Carrier {
    /** The app's first word. */
    private hello: Said<"hello"> | null = null;
    /** Whether the two go by a number, which is known from the first word on. */
    private agreed = false;
    private asks = 0;
    /** What was asked before the first word, and is not sent yet. */
    private readonly held = new Set<Ask>();
    /** What was sent and is not over, by its number. */
    private readonly sent = new Map<number, Ask>();
    /** The layers open, as last said before the first word. */
    private open: number | null = null;
    /** The look the app has, by its first word or from this page since. */
    private look: AppLook | null = null;
    private standing: AppStanding | null = null;
    /** The newest UI the app named. */
    private newest: string | null = null;
    private readonly saidListeners = new Set<() => void>();
    private readonly backListeners = new Set<() => void>();
    private readonly pressListeners = new Set<() => void>();
    private readonly standingListeners = new Set<() => void>();
    private readonly uiListeners = new Set<() => void>();
    private readonly viewListeners = new Set<(view: string) => void>();
    private readonly openListeners = new Set<(session: number) => void>();
    /** The session of the notice pressed last, while nobody has heard of it. */
    private wanted: number | null = null;
    /** Opens the field for photos that the app was told of last; `null` once it did. */
    private opensField: OpensField | null = null;
    /** How many words the app has still to give, one for each field it was told of. */
    private wordsDue = 0;

    private readonly shares = new SharesOfApp(
        (says) => this.say(says),
        (address) => this.page.load(address),
    );

    constructor(
        private readonly port: AppPort,
        private readonly page: PageAround,
    ) {
        port.onmessage = ({ data }) => this.heard(readApp(data));
        port.postMessage(written({ type: "hello", speaks: SPOKEN }));
    }

    readonly app: PhoneApp = {
        said: () => this.hello !== null,
        offers: (offer) => this.hello?.offers.includes(offer) ?? false,
        host: () => this.hello?.host ?? null,
        clock: () => this.hello?.clock ?? null,
        look: () => this.look,
        keepLook: (look) => this.keepLook(look),
        drafts: () => this.hello?.drafts ?? [],
        takeDrafts: () => this.sayOfDrafts({ type: "drafts" }),
        keepDraft: (place, text) =>
            this.sayOfDrafts({ type: "draft", place, ...(text === null ? {} : { text }) }),
        onPress: (listener) => added(this.pressListeners, listener),
        onSaid: (listener) => added(this.saidListeners, listener),
        layers: (open) => {
            this.open = open;
            this.sayLayers();
        },
        onBack: (listener) => added(this.backListeners, listener),
        showOwnScreen: () => {
            if (this.app.offers("own-screen")) {
                this.say({ type: "own-screen" });
            }
        },
        announceChoice: (open) => this.announceChoice(open),
        onViewFailed: (listener) => added(this.viewListeners, listener),
        waiting: (sessions) => {
            if (this.app.offers("notices")) {
                this.say({ type: "waiting", sessions });
            }
        },
        onOpen: (listener) => this.onOpen(listener),
        shares: this.shares,
    };

    /** Says it to an app that goes by a number the page speaks, and to no other. */
    say(says: PageSays) {
        if (this.agreed) {
            this.port.postMessage(written(says));
        }
    }

    private heard(said: AppSays | Unread | null) {
        switch (said?.type) {
            case "hello":
                this.greeted(said);
                break;
            case "answer":
                this.sent.get(said.id)?.answer(said);
                break;
            case "piece":
                this.pieceCame(said);
                break;
            case "failed":
                this.sent.get(said.id)?.fail();
                break;
            case "unread":
                this.sent.get(said.id)?.unread();
                break;
            case "standing":
                this.stands(said);
                break;
            case "back":
                tellAll(this.backListeners);
                break;
            case "choose":
                this.gaveWord(said.word);
                break;
            case "view-failed":
                this.viewFailed(said.view);
                break;
            case "open":
                this.opens(said.session);
                break;
            case "ui":
                this.newest = said.fingerprint;
                this.lookedAtUi();
                break;
            case "share":
            case "share-content":
            case "share-gone":
                this.shares.heard(said);
                break;
        }
    }

    /** The app's first word. It has but one. */
    private greeted(hello: Said<"hello">) {
        if (this.hello !== null) {
            return;
        }
        this.hello = hello;
        this.look = hello.look;
        this.agreed = hello.picked !== null && SPOKEN.includes(hello.picked);
        this.sayNewer();
        if (this.app.offers("share")) {
            this.say({ type: "shares" });
        }
        this.sayLayers();
        for (const ask of this.held) {
            this.goesOut(ask);
        }
        this.held.clear();
        this.lookedAtUi();
        tellAll(this.saidListeners);
    }

    private sayNewer() {
        const all = Object.entries(BRINGS) as [AppOffer, string][];
        const missing = all.filter(([offer]) => !this.app.offers(offer)).slice(0, MOST_BRINGS);
        if (missing.length > 0) {
            this.say({ type: "newer", text: missing.map(([, brings]) => brings).join("\n") });
        }
    }

    private keepLook(look: AppLook) {
        const { text, background } = look;
        const same = this.look?.text === text && this.look.background === background;
        if (same || !this.app.offers("look")) {
            return;
        }
        this.look = look;
        this.say({ type: "look", text, ...(background === null ? {} : { background }) });
    }

    private sayOfDrafts(says: PageSays) {
        if (this.app.offers("drafts")) {
            this.say(says);
        }
    }

    private announceChoice(open: OpensField) {
        if (!this.app.offers("views")) {
            open(null);
            return;
        }
        const once: OpensField = (word) => {
            if (this.opensField === once) {
                this.opensField = null;
                open(word);
            }
        };
        this.opensField = once;
        this.wordsDue += 1;
        this.say({ type: "choosing" });
        setTimeout(once, CHOOSE_WITHIN, null);
    }

    /** One that is not the last still due answers an earlier press, and is good for nothing. */
    private gaveWord(word: string) {
        this.wordsDue = Math.max(0, this.wordsDue - 1);
        if (this.wordsDue === 0) {
            this.opensField?.(word);
        }
    }

    private viewFailed(view: string) {
        for (const listener of this.viewListeners) {
            listener(view);
        }
    }

    private opens(session: number) {
        this.wanted = this.openListeners.size === 0 ? session : null;
        for (const listener of this.openListeners) {
            listener(session);
        }
    }

    private onOpen(listener: (session: number) => void): Unsubscribe {
        const { wanted } = this;
        this.wanted = null;
        const unheard = added(this.openListeners, listener);
        if (wanted !== null) {
            listener(wanted);
        }
        return unheard;
    }

    /** How many are open, once anybody said it: to the app none is until then. */
    private sayLayers() {
        if (this.open !== null) {
            this.say({ type: "layers", open: this.open });
        }
    }

    readonly fetch = (path: string, init: RequestInit = {}): Promise<Response> =>
        new Promise((done, failed) => {
            if (init.signal?.aborted) {
                failed(init.signal.reason);
                return;
            }
            this.asks += 1;
            const ask = new Ask(this.asks, path, init, this, { done, failed });
            if (this.hello === null) {
                this.held.add(ask);
            } else {
                this.goesOut(ask);
            }
        });

    private goesOut(ask: Ask) {
        if (this.agreed) {
            if (ask.isPress) {
                tellAll(this.pressListeners);
            }
            this.sent.set(ask.id, ask);
            ask.send();
        } else {
            ask.fail();
        }
    }

    over(ask: Ask): boolean {
        this.held.delete(ask);
        return this.sent.delete(ask.id);
    }

    private pieceCame(piece: Said<"piece">) {
        const ask = this.sent.get(piece.id);
        if (ask === undefined) {
            this.say({ type: "took", id: piece.id, pieces: 1 });
        } else {
            ask.piece(piece);
        }
    }

    /**
     * What the page's link is while it is down. With the app's own link up it is only being made
     * too, over that one: where the host does not answer on it, the app gives it up and says so.
     */
    cause(): LinkDown {
        return causeOf(this.standing) ?? "connecting";
    }

    /** The first the app says of its link is how it stands, and no change. */
    private stands(standing: AppStanding) {
        const before = this.standing;
        this.standing = standing;
        const same = before?.up === standing.up && causeOf(before) === causeOf(standing);
        if (before !== null && !same) {
            tellAll(this.standingListeners);
        }
    }

    onStanding(listener: () => void): Unsubscribe {
        return added(this.standingListeners, listener);
    }

    /** With no word of which UI is the page's own, none is newer: the page could go round. */
    private isNewerUi(): boolean {
        const own = this.hello?.ui ?? null;
        return own !== null && this.newest !== null && this.newest !== own;
    }

    private lookedAtUi() {
        if (this.isNewerUi()) {
            tellAll(this.uiListeners);
            this.uiListeners.clear();
        }
    }

    onUiChanged(listener: () => void): Unsubscribe {
        if (this.isNewerUi()) {
            listener();
            return () => undefined;
        }
        return added(this.uiListeners, listener);
    }
}

/** What `page` in the phone app reaches the host by: the app at `port`. */
export function bridgeTransport(port: AppPort, page: PageAround): Transport {
    const bridge = new Bridge(port, page);
    return {
        fetch: bridge.fetch,
        storage: null,
        hostname: page.hostname,
        open: (url) => page.open(url),
        cause: () => bridge.cause(),
        tryNow: () => bridge.say({ type: "try" }),
        onDoubt: (listener) => {
            const unheard = bridge.onStanding(listener);
            const unseen = page.onShown(listener);
            return () => {
                unheard();
                unseen();
            };
        },
        onUiChanged: (listener) => bridge.onUiChanged(listener),
        holdsLink: true,
        findsOut: true,
        app: bridge.app,
    };
}

/**
 * The app's end where the page is in the phone app, `null` anywhere else: by the object that the app
 * puts into the page alone, never by what the browser calls itself, which anyone can change.
 */
export function appPort(): AppPort | null {
    const port: Partial<AppPort> | undefined = Reflect.get(globalThis, "swarmedApp");
    return typeof port?.postMessage === "function" ? (port as AppPort) : null;
}

/** The browser this page is in, for `bridgeTransport`. */
export function pageAround(): PageAround {
    return {
        hostname: window.location.hostname,
        load: (address) => fetch(address, { cache: "no-store" }),
        open: (url) => void window.open(url, "_blank", "noopener,noreferrer"),
        onShown: (listener) => {
            const looked = () => {
                if (document.visibilityState === "visible") {
                    listener();
                }
            };
            document.addEventListener("visibilitychange", looked);
            return () => document.removeEventListener("visibilitychange", looked);
        },
    };
}
