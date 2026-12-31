import type { AppPort, PageAround } from "./api/bridge";
import { type AppSays, cut, type PageSays, UNDER_WAY } from "./api/bridgeMessages";

// For tests of a page in the phone app: an app that says what the test has it say, keeps to the
// pieces that may be under way, and notes all it is told. As the real one it answers a moment later,
// never while the page is still asking.

type Said<Says extends { type: string }, Type extends Says["type"]> = Extract<Says, { type: Type }>;

/** An ask of the page's, with its body put together. */
export interface Asked {
    id: number;
    method: string;
    path: string;
    headers: Record<string, string>;
    body: string;
}

/** What an ask is answered with: a head and all of its body, or "failed". */
export type Served = { status?: number; body: unknown } | "failed";

/** The app's first word where a test says nothing else: an app that offers nothing yet. */
export const HELLO: Said<AppSays, "hello"> = {
    type: "hello",
    picked: 1,
    version: "0.1.0",
    ui: "aa".repeat(32),
    offers: [],
    host: { name: "Studio", colour: "blue" },
    clock: null,
    look: null,
    drafts: [],
};

/** The pieces of one answer that wait for the page to take others. */
interface Sending {
    waiting: Said<AppSays, "piece">[];
    underWay: number;
}

/** What the app is and does, where a test wants it otherwise. */
export interface Script {
    /** Its first word; `null` to have the test say it. */
    hello?: Said<AppSays, "hello"> | null;
    /** What it answers an ask with; nothing where the test answers it, or nobody does. */
    serve?: (asked: Asked) => Served | undefined;
    /** How long a piece of an answer is at most. */
    piece?: number;
}

export class TestApp implements AppPort {
    onmessage: AppPort["onmessage"] = null;
    /** All the page said, in its order. */
    readonly told: PageSays[] = [];
    readonly asked: Asked[] = [];
    private readonly sending = new Map<number, Sending>();

    constructor(private readonly script: Script = {}) {}

    postMessage(message: string) {
        const says = JSON.parse(message) as PageSays;
        this.told.push(says);
        switch (says.type) {
            case "hello":
                this.greet();
                break;
            case "ask":
                this.asked.push({ ...says, body: "" });
                this.serve(says.id, says.pieces === 0);
                break;
            case "piece":
                this.ofId(says.id).body += says.text;
                this.serve(says.id, says.last);
                break;
            case "took":
                this.taken(says);
                break;
        }
    }

    /** What the page said of kind `type`. */
    toldOf<Type extends PageSays["type"]>(type: Type): Said<PageSays, Type>[] {
        return this.told.filter((says): says is Said<PageSays, Type> => says.type === type);
    }

    /** The asks for `path`. */
    askedFor(path: string): Asked[] {
        return this.asked.filter((asked) => asked.path === path);
    }

    /** Says `said` now, whatever it is. */
    says(said: unknown) {
        this.onmessage?.({ data: JSON.stringify(said) });
    }

    /** The head of the answer to ask `id`. */
    answers(id: number, status = 200, headers: Record<string, string> = {}) {
        this.says({ type: "answer", id, status, headers });
    }

    /** More of the body of ask `id`: at once, or as soon as no more pieces than may be are under way. */
    sends(id: number, texts: string[], ends = false) {
        const sending = this.sending.get(id) ?? { waiting: [], underWay: 0 };
        this.sending.set(id, sending);
        for (const [at, text] of texts.entries()) {
            const last = ends && at === texts.length - 1;
            sending.waiting.push({ type: "piece", id, text, last });
        }
        this.goesOn(sending);
    }

    /** How many pieces of the answer to ask `id` wait for the page. */
    waiting(id: number): number {
        return this.sending.get(id)?.waiting.length ?? 0;
    }

    private goesOn(sending: Sending) {
        while (sending.underWay < UNDER_WAY) {
            const piece = sending.waiting.shift();
            if (piece === undefined) {
                return;
            }
            sending.underWay += 1;
            this.says(piece);
        }
    }

    private taken({ id, pieces }: Said<PageSays, "took">) {
        const sending = this.sending.get(id);
        if (sending !== undefined) {
            sending.underWay -= pieces;
            queueMicrotask(() => this.goesOn(sending));
        }
    }

    private greet() {
        const { hello = HELLO } = this.script;
        if (hello !== null) {
            queueMicrotask(() => this.says(hello));
        }
    }

    private ofId(id: number): Asked {
        const asked = this.asked.find((one) => one.id === id);
        if (asked === undefined) {
            throw new Error(`a piece came before its ask ${id}`);
        }
        return asked;
    }

    /** Answers ask `id` by the script, once `whole`. */
    private serve(id: number, whole: boolean) {
        const served = whole ? this.script.serve?.(this.ofId(id)) : undefined;
        if (served !== undefined) {
            queueMicrotask(() => this.answerWith(id, served));
        }
    }

    private answerWith(id: number, served: Served) {
        if (served === "failed") {
            this.says({ type: "failed", id });
            return;
        }
        const { status = 200, body } = served;
        this.answers(id, status, { "Content-Type": "application/json" });
        this.sends(id, cut(JSON.stringify(body), this.script.piece), true);
    }
}

/** A page around the bridge, which the test has come back into view with `show`. */
export function testPage() {
    const shown = new Set<() => void>();
    const opened: string[] = [];
    /** What the app has at its own door, by its address; nothing is there but what the test puts there. */
    const doors = new Map<string, () => Response>();
    const page: PageAround = {
        hostname: "app.swarmed.invalid",
        load: async (address) => doors.get(address)?.() ?? new Response(null, { status: 404 }),
        open: (url) => void opened.push(url),
        onShown: (listener) => {
            shown.add(listener);
            return () => void shown.delete(listener);
        },
    };
    const show = () => {
        for (const listener of shown) {
            listener();
        }
    };
    return { page, opened, show, doors };
}
