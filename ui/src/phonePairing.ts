import type { Api, Unsubscribe } from "./api/client";
import type { PhonePairingEvent, PhonePairingStart } from "./api/types";

// A pairing of the phone app as its dialog has it (`PhonePairingDialog.tsx`): what the app told of
// it, put together, and what the dialog shows at each stage. All of pairing is decided in the core,
// and so are its words (`phone_pairing.rs` and `phone_words.rs` there): here is only what is drawn
// where. Pure but for `Pairings`, which is told whom to ask, so that all of it can be tested.

/** What became of the user's answer: none given, on its way to the app, or counted there. */
type Answer = "none" | "sent" | "counted";

/** A pairing as it is known so far. */
export interface Pairing {
    /** `null` until the app has said which it is: what is heard before that waits in `early`. */
    id: number | null;
    /**
     * The code, for as long as a phone can use it. It is in no other place of the page, and gone
     * from here once a phone used it or the pairing is over.
     */
    code: Pick<PhonePairingStart, "code" | "qr"> | null;
    heard: PhonePairingEvent | null;
    early: PhonePairingEvent[];
    answer: Answer;
    /** Why the last answer did not count, until the next one, a new pairing or an end by itself. */
    refused: string | null;
    /** Why there is no pairing at all, in words. */
    failed: string | null;
}

/** A pairing asked for that the app has said nothing of yet. */
export const ASKED: Pairing = {
    id: null,
    code: null,
    heard: null,
    early: [],
    answer: "none",
    refused: null,
    failed: null,
};

/** `pairing` once the app has said which one it is, with what was heard of it before that. */
export function begun(pairing: Pairing, start: PhonePairingStart): Pairing {
    const { id, code, qr } = start;
    const now: Pairing = { ...pairing, id, code: { code, qr }, early: [] };
    return pairing.early.reduce(heardOf, now);
}

/** What the app says of an answer that the pairing's end was ahead of (`phone_words.rs`). */
const TOO_LATE = "came too late";

/** `pairing` once `event` was heard: one of another pairing, such as the one before, is nothing. */
export function heardOf(pairing: Pairing, event: PhonePairingEvent): Pairing {
    if (pairing.id === null) {
        return { ...pairing, early: [...pairing.early, event] };
    }
    if (event.id !== pairing.id) {
        return pairing;
    }
    const { stage } = event;
    const usable = stage === "connecting" || stage === "no_way_in" || stage === "waits";
    // Heard again while the answer is on its way, a question is still the one that was answered.
    const same = stage === "asks" && pairing.answer === "sent";
    const ended = stage === "paired" || stage === "over";
    const { refused } = pairing;
    return {
        ...pairing,
        heard: event,
        code: usable ? pairing.code : null,
        answer: same ? "sent" : "none",
        // Nobody is asked again once it has ended. Told before the end, only that it came too late
        // is about that end.
        refused: ended && !refused?.includes(TOO_LATE) ? null : refused,
    };
}

/** `pairing` with the user's answer on its way. */
export function answering(pairing: Pairing): Pairing {
    return { ...pairing, answer: "sent", refused: null };
}

/**
 * `pairing` once the app took the answer: it counted, or paired nobody for the reason `why`. What
 * came of one that counted is heard, and may have been already.
 */
export function answered(pairing: Pairing, why: string | null): Pairing {
    if (why !== null) {
        return { ...pairing, answer: "none", refused: why };
    }
    return pairing.answer === "sent" ? { ...pairing, answer: "counted" } : pairing;
}

/**
 * What the square at the dialog's left holds: something coming, the code, the number coming, the
 * number, that a phone was paired, or the button for a new code.
 */
export type Square = "coming" | "code" | "number_coming" | "number" | "paired" | "again";

/** What the dialog shows of a pairing. */
export interface Shown {
    heading: string;
    /** How it stands, in the app's words; `null` before the first of them. */
    said: string | null;
    square: Square;
    /** The code, only while a phone can use it. */
    code: Pick<PhonePairingStart, "code" | "qr"> | null;
    /** What the phone calls itself: a stranger's text. */
    name: string | null;
    /** The four digits to compare, only while the user is asked. */
    number: string | null;
    /** What ends by itself: when, in seconds since 1970, and what is said round the time left. */
    until: { at: number; before: string; after: string } | null;
    /** Whether an answer counts now: only while a phone asks and none was given. */
    answers: boolean;
}

/** What is shown where a stage has nothing of its own to show. */
const PLAIN: Omit<Shown, "heading" | "said"> = {
    square: "coming",
    code: null,
    name: null,
    number: null,
    until: null,
    answers: false,
};

/** What the dialog shows while `pairing` stands as it does. */
export function shownOf(pairing: Pairing): Shown {
    const { heard, failed } = pairing;
    if (failed !== null) {
        return { ...PLAIN, heading: "No pairing was started", said: failed, square: "again" };
    }
    if (heard === null) {
        return { ...PLAIN, heading: "Connecting", said: null };
    }
    return { ...PLAIN, said: heard.said, ...ofStage(pairing, heard) };
}

/** What is `heard`'s stage's own among what is shown. */
function ofStage(pairing: Pairing, heard: PhonePairingEvent): Partial<Shown> & { heading: string } {
    switch (heard.stage) {
        case "connecting":
            return { heading: "Connecting" };
        case "no_way_in":
            return { heading: "No phone can connect" };
        case "waits":
            return {
                heading: "Scan the code with the phone app",
                // An event can come before the code it speaks of.
                square: pairing.code === null ? "coming" : "code",
                code: pairing.code,
                until: { at: heard.until, before: "Good for ", after: ", and for one phone." },
            };
        case "scanned":
            return {
                heading: "A phone used the code",
                square: "number_coming",
                name: heard.name,
            };
        case "asks":
            return {
                heading: "Is this number on your phone?",
                square: "number",
                name: heard.name,
                number: heard.number,
                until: { at: heard.until, before: "Answer within ", after: "." },
                answers: pairing.answer === "none",
            };
        case "paired":
            return { heading: "Paired", square: "paired", name: heard.name };
        case "over":
            return { heading: "No phone was paired", square: "again" };
    }
}

/** What of the app a pairing needs. */
type PairingApi = Pick<
    Api,
    "onPhonePairing" | "phonePairingStart" | "phonePairingAnswer" | "phonePairingEnd"
>;

/** What the dialog hands over: where a pairing is drawn, and where a failure to end one is said. */
interface Draws {
    show(pairing: Pairing): void;
    report(error: unknown): void;
}

/**
 * The pairings of one opening of the dialog, one after another: the first starts as this is made,
 * and each is drawn with `show` as it changes, until `close`.
 *
 * It is listened to before it is started, since the app may tell of a pairing before it has
 * answered which one it is. Closed before that answer is there, the pairing is ended as that comes:
 * nobody would see its code.
 */
export class Pairings {
    private pairing = ASKED;
    private closed = false;
    private readonly listening: Promise<Unsubscribe>;

    constructor(
        private readonly api: PairingApi,
        private readonly draws: Draws,
    ) {
        this.listening = api.onPhonePairing((event) => this.now(heardOf(this.pairing, event)));
        void this.start();
    }

    /** Answers the question that is open; nothing while none is, or once one is given. */
    answer(yes: boolean): void {
        const { id } = this.pairing;
        if (id === null || !shownOf(this.pairing).answers) {
            return;
        }
        this.now(answering(this.pairing));
        const came = (why: string | null) => {
            // Another pairing may have taken its place meanwhile.
            if (this.pairing.id === id) {
                this.now(answered(this.pairing, why));
            }
        };
        this.api.phonePairingAnswer(id, yes).then(came, (error: unknown) => came(String(error)));
    }

    /** Starts another, once the one before is over. */
    again(): void {
        if (shownOf(this.pairing).square === "again") {
            this.now(ASKED);
            void this.start();
        }
    }

    /** Ends what is open and forgets the code, however the dialog was closed. */
    close(): void {
        this.closed = true;
        const { id } = this.pairing;
        this.pairing = ASKED;
        if (id !== null) {
            this.end(id);
        }
        this.listening.then((stop) => stop()).catch(() => undefined);
    }

    private now(next: Pairing) {
        if (!this.closed && next !== this.pairing) {
            this.pairing = next;
            this.draws.show(next);
        }
    }

    private end(id: number) {
        this.api.phonePairingEnd(id).catch(this.draws.report);
    }

    private async start() {
        try {
            await this.listening;
            if (this.closed) {
                return;
            }
            const started = await this.api.phonePairingStart();
            if (this.closed) {
                this.end(started.id);
            } else {
                this.now(begun(this.pairing, started));
            }
        } catch (error) {
            this.now({ ...ASKED, failed: String(error) });
        }
    }
}
