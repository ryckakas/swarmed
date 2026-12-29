import { AnswerGone, AnswerLost, type NamedPress, NotSent } from "./client";
import { changes, type LinkLimits } from "./linkStanding";

// A press: what the user pressed in a window elsewhere, which the Mac does once and never twice
// (`swarmed-protocol`'s `press.rs`, `swarmed-serve`'s `presses.rs`). Which calls are one, how each
// is named, and what the Mac's words for what came of it mean here. How the link sends the name and
// asks is `http.ts`'s.
//
// - One call has one key, made as it is made, and goes out once. The key is for asking after it
//   alone: nothing here or in `http.ts` ever sends a call again.
// - Only the Mac's own word says that a press was done, or that it was not. Whatever is not one of
//   its words leaves it unknown (`AnswerLost`).
// - Told that a press was not done, the page can rely on it: the Mac takes the key no more, so the
//   call starts nothing if it arrives after all.
// - A key is for one device and one run of the Mac's Swarmed. After either changed, the answer
//   would be about nothing, so none is asked for.

/** The header that holds a press's key. */
export const PRESS_HEADER = "Swarmed-Press";

/** The header that holds the run of the Mac's Swarmed a press is meant for. */
export const RUN_HEADER = "Swarmed-Run";

/** Where the Mac says what came of a press. */
export const PRESS_PATH = "/api/press";

/** The Mac's answer to a call whose press it did not do, or not now. */
export const PRESS_REFUSED = 409;

/**
 * What changes something and goes out without a name, so that nobody finds out what came of it.
 * Any other change has one, also one the Mac serves later and this page does not know.
 */
export const UNNAMED: ReadonlySet<string> = new Set([
    // Typed or pointed: many a second, each worth nothing a moment later.
    "terminal_write",
    "claude_terminal_write",
    "browser_mouse",
    "browser_key",
    "browser_text",
    "device_touch",
    "device_key",
    "device_text",
    "device_wheel",
    // Only a step before what was pressed, which would go out late once such a step was found done.
    "session_images_keep",
    "task_name_for",
    "session_queue_hold",
    // Sent without a press.
    "session_mark_read",
    "session_queue_let_go",
]);

/** Whether a call of `command` is a press, which the page can ask after. */
export function isPress(command: string): boolean {
    return changes(command) && !UNNAMED.has(command);
}

/** How many bytes a key is made of: no two are alike by chance. */
const KEY_BYTES = 16;

/**
 * A key no other press has. Not by `crypto.randomUUID`, which a browser has only on pages that
 * came over https: the Mac's comes over http.
 */
export function newKey(): string {
    const bytes = crypto.getRandomValues(new Uint8Array(KEY_BYTES));
    return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

/** What came of a press. */
export type Came =
    /** It was run, and answered or refused as `status` and `answer` say. */
    | { press: "done"; status: number; answer: unknown }
    /** It was not run, and will not be. */
    | { press: "not_done" }
    /**
     * The Mac got it, and does not say whether it did or refused it, now or later: it no longer
     * knows, or keeps the answer to itself, as it does once terminals are not served any more to a
     * device that they were served to at the press. Such a press may still be running.
     */
    | { press: "answer_gone" }
    /** The Mac cannot say, now or later. */
    | { press: "unknown" };

export const UNKNOWN: Came = { press: "unknown" };

/** What the Mac's answer to `PRESS_PATH` says came of the press asked after. */
export function cameOf(body: unknown): Came {
    const word = field(body, "press");
    if (word === "not_done" || word === "answer_gone") {
        return { press: word };
    }
    const status = field(body, "status");
    const answer = field(body, "answer");
    // One without an answer is cut short, and "nothing" is written as null.
    if (word === "done" && typeof status === "number" && answer !== undefined) {
        return { press: "done", status, answer };
    }
    return UNKNOWN;
}

/**
 * What the Mac's refusal of a call (`PRESS_REFUSED`) says of its press; `null` where the refusal is
 * about something else, whose words then stand. Another run of the Mac's Swarmed did nothing now,
 * but that does not say that nothing was done: a browser may send a request a second time by
 * itself, where the connection it had kept open turns out to be closed, and the run before may
 * have taken the first. A key used for another call (`not_this`) is no less unknown.
 */
export function refusedPress(body: unknown): Came | null {
    const word = field(body, "press");
    if (word === undefined || word === null) {
        return null;
    }
    if (word === "void") {
        return { press: "not_done" };
    }
    return word === "answer_gone" ? { press: word } : UNKNOWN;
}

/** A press as it was sent. */
export interface Press {
    key: string;
    run: string;
    /**
     * The token it went with, which says whose it is: another device's key says nothing of it.
     * `null` over a transport that is paired by itself, which stays the same device.
     */
    token: string | null;
}

/** The headers that name `press`, the one place its key goes; none for a call that is none. */
export function namedBy(press: Press | null): Record<string, string> {
    return press === null ? {} : { [PRESS_HEADER]: press.key, [RUN_HEADER]: press.run };
}

/** What asking after one press needs of the link to the Mac. */
export interface Asks {
    /** Whether the link is up. */
    isUp(): boolean;
    /** Resolves once it is, or `over` has ended. */
    untilUp(over: AbortSignal): Promise<void>;
    /** What the Mac says of the press now; `null` where it is to be asked again. */
    ask(over: AbortSignal): Promise<Came | null>;
    /** How long to go on asking, to wait after a question without an answer, and for a link. */
    limits: Pick<LinkLimits, "foundOut" | "askAgain" | "attempt" | "answer">;
}

/**
 * Asks what came of a press, again and again until the Mac says it, it can say nothing of it any
 * more (`ended`), or the limit is over: `null` then, as it may still say it later. A question the
 * Mac holds open is no failure, as it does while the press still runs.
 *
 * The limit's end alone settles nothing while there is no link, which may be coming back just then
 * with the page. So the call has as long again as it takes at most to look at the link there was,
 * to make a new one and to be answered over it. With no link by then it ends all the same.
 */
export async function findOut(asks: Asks, ended: AbortSignal): Promise<Came | null> {
    const { foundOut, askAgain, attempt, answer } = asks.limits;
    const over = new AbortController();
    const end = () => over.abort();
    let stop = afterRunning(foundOut, askAgain, () => {
        if (asks.isUp()) {
            end();
        } else {
            stop = afterRunning(answer + attempt + answer, askAgain, end);
        }
    });
    ended.addEventListener("abort", end);
    try {
        while (!(ended.aborted || over.signal.aborted)) {
            await asks.untilUp(over.signal);
            const came = over.signal.aborted ? null : await asks.ask(over.signal);
            if (came !== null) {
                return came;
            }
            await pause(askAgain, over.signal);
        }
        return ended.aborted ? UNKNOWN : null;
    } finally {
        stop();
        ended.removeEventListener("abort", end);
    }
}

/**
 * Calls `over` once the page has run for `ms`, unless what it returns is called before. It counts
 * steps of a timer and never looks at the clock: a page that is frozen, as on a locked phone,
 * counts none, and a browser that ends a timer at once as the page wakes takes one step, not the
 * rest.
 */
export function afterRunning(ms: number, step: number, over: () => void): () => void {
    let left = Math.ceil(ms / step);
    const steps = setInterval(() => {
        left -= 1;
        if (left <= 0) {
            clearInterval(steps);
            over();
        }
    }, step);
    return () => clearInterval(steps);
}

/** Waits `ms` milliseconds, or until `over` ends. */
function pause(ms: number, over: AbortSignal): Promise<void> {
    return new Promise((goOn) => {
        const done = () => {
            clearTimeout(timer);
            over.removeEventListener("abort", done);
            goOn();
        };
        const timer = setTimeout(done, ms);
        over.addEventListener("abort", done);
        if (over.aborted) {
            done();
        }
    });
}

function field(of: unknown, name: string): unknown {
    return typeof of === "object" && of !== null
        ? (of as Record<string, unknown>)[name]
        : undefined;
}

/**
 * The presses of which it need not be said that the Mac got them and no longer knows what came of
 * them: whether they were done or refused, the screens show it by themselves as they are read
 * again. Every other rejects with `AnswerGone`, for whoever made the call to find out what is there.
 * So does each that takes a message or a title along, which would be lost with a refusal nobody
 * hears of, each that something is said or done after, as the browser is started again after a stop,
 * and the answer to a request, which is held until it is known. What only reads may follow.
 */
export const ANSWER_UNUSED: ReadonlySet<string> = new Set([
    "session_interrupt",
    "session_pin",
    "session_snooze",
    // Only what reads follows it: the tree, which shows whether it is back, and its conversation.
    "session_reopen",
    "task_setup",
    "task_setup_stop",
    "task_start_anyway",
    "claude_terminal_close",
    "browser_go",
    "browser_tab_close",
    "browser_dialog",
    "browser_pick_end",
    "device_stop",
]);

/** A call the Mac did not run now, for what its press says. Never for the user: `settledBy` is. */
export class PressRefused extends Error {
    constructor(readonly came: Came) {
        super("the Mac did not run a press");
    }
}

/** What a press the Mac never ran is told as. */
export const NOT_DONE_SAID = "Not sent: the Mac did not get this.";

/**
 * What a call of `command` answers, or rejects with, now that `came` came of it. `ask` asks once
 * more, where that may still tell.
 */
export function settledBy(command: string, came: Came, ask?: () => Promise<unknown>): unknown {
    switch (came.press) {
        case "done":
            if (came.status >= 200 && came.status < 300) {
                return came.answer;
            }
            throw refusalOf(came.answer, `The Mac answered ${came.status}`);
        case "not_done":
            throw new NotSent(NOT_DONE_SAID);
        case "answer_gone":
            if (ANSWER_UNUSED.has(command)) {
                return undefined;
            }
            throw new AnswerGone();
        case "unknown":
            throw new AnswerLost(ask);
    }
}

/** The words of a refusal: the Mac's `{error}`, else `otherwise`. */
export function refusalOf(body: unknown, otherwise: string): string {
    const error = field(body, "error");
    return error === undefined ? otherwise : String(error);
}

/** Something said of a call once, for those who listen before it and after. */
class Word<Said> {
    private said: { it: Said } | null = null;
    private readonly told = new Set<(it: Said) => void>();

    readonly say = (it: Said) => {
        this.said = { it };
        for (const told of this.told) {
            told(it);
        }
        this.told.clear();
    };

    hear(told: (it: Said) => void) {
        if (this.said === null) {
            this.told.add(told);
        } else {
            told(this.said.it);
        }
    }
}

/** What a call under way says of itself: the name it goes out by, and that its answer was lost. */
export interface Says {
    named: (press: NamedPress) => void;
    sought: () => void;
}

/**
 * What the calls under way said of themselves, by the promise their caller holds, for
 * `RemoteLink.whenSought` and `RemoteLink.whenNamed`.
 */
export class Sought {
    private readonly calls = new WeakMap<
        Promise<unknown>,
        { named: Word<NamedPress>; sought: Word<void> }
    >();

    /**
     * Makes `call`, which is handed what says that its answer was lost and is being looked for, and
     * what says its name.
     */
    run<T>(call: (sought: Says["sought"], named: Says["named"]) => Promise<T>): Promise<T> {
        const one = { named: new Word<NamedPress>(), sought: new Word<void>() };
        const answer = call(one.sought.say, one.named.say);
        this.calls.set(answer, one);
        return answer;
    }

    /** Calls `told` once the answer to `call` is being looked for: at once where it is already. */
    when(call: Promise<unknown>, told: () => void) {
        this.calls.get(call)?.sought.hear(told);
    }

    /** Calls `told` with the name `call` goes out by, right before it does: at once where it has. */
    whenNamed(call: Promise<unknown>, told: (press: NamedPress) => void) {
        this.calls.get(call)?.named.hear(told);
    }
}
