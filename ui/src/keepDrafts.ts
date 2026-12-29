import type { Api, PhoneApp } from "./api/client";
import { hasRoom, type KeptPlace } from "./keptDrafts";
import { NOTHING_KEPT, useKept } from "./keptNotes";
import { type Source, sourcesNow } from "./keptSources";
import { useLostMessages } from "./lostMessages";
import { useOnTheirWay } from "./onTheirWay";
import { goOnWith, newWhereKept, putBack, type Unsettled, withoutUnlisted } from "./putKeptBack";
import { useStore } from "./store";
import { useLeaving } from "./takeBack";

// Hands the phone app what was typed and not sent, for the page after this one: Android ends the app
// in the background whenever it likes, and the page with it. The app keeps it encrypted on the phone,
// for this host alone. In a browser nothing is handed to anybody, and nothing is stored by the page
// itself anywhere, in the app neither.
//
// - What the app kept is taken back as its first word arrives, before React draws, so that nothing
//   pops in (`putKeptBack.ts`). From then on the page says each change.
// - A change goes out at most `LONGEST` after it, however fast one types on; and at once as the page
//   is hidden, before a press, before the phone's photo chooser opens (`handOverDrafts`), and where
//   something was sent or cleared, which is to be on no disk any longer than it must.
// - A press goes out only after what is said here before it is on the phone's disk. So a text that
//   may be sent by it says so before that (`onTheirWay.ts`), and one that says nothing was not sent.
// - What is added goes out before what is removed: words that move from New into a session are at one
//   of the two at any moment. Together with that, all in one go once the page has done what it is at,
//   as a box is emptied in one step and filled in the next.
// - Of what does not fit nothing is kept, as an older text there would be another than what is typed.
//   The box says so (`keptNotes.ts`), and it is tried again with each change. The same holds for one
//   that cannot be handed over for another reason, and the others go out all the same.
// - Nothing in here may stop the page, which would do so at each start again. And nothing that was
//   thrown is told to anybody or logged: it may hold what was typed.

/** How long a change waits at most for others to go with it, in milliseconds. */
export const LONGEST = 300;

/** Runs `run`, whatever becomes of it, and says whether it ended well. */
function quietly(run: () => void): boolean {
    try {
        run();
        return true;
    } catch {
        return false;
    }
}

/** What of the store a kept text is written from. */
const FROM = [
    "drafts",
    "newTaskDrafts",
    "newSessionDrafts",
    "newTaskIssues",
    "newTaskPulls",
    "reviews",
    "creating",
    "newStarted",
] as const;

class Keeper {
    /** What the app has, by the places' names: what this page cannot read too, which takes room. */
    private readonly kept: Map<string, string>;
    /** What the text at each place was written from, as it was handed over last. */
    private readonly had = new Map<string, Source["from"]>();
    private timer: ReturnType<typeof setTimeout> | undefined;
    private isSoon = false;
    private readonly ends: (() => void)[] = [];

    constructor(private readonly app: PhoneApp) {
        this.kept = new Map(app.drafts().map(({ place, text }) => [place, text]));
    }

    /** Hands over each change from now on. What is there already is what the app had. */
    follow() {
        for (const [name, { from }] of sourcesNow()) {
            this.had.set(name, from);
        }
        const soon = () => this.soon();
        this.ends.push(
            useStore.subscribe((state, before) => {
                if (FROM.some((field) => state[field] !== before[field])) {
                    quietly(() => this.changed());
                }
            }),
            useOnTheirWay.subscribe(soon),
            useLostMessages.subscribe(soon),
            useLeaving.subscribe(soon),
            this.app.onPress(() => this.handOver()),
        );
    }

    stop() {
        clearTimeout(this.timer);
        for (const end of this.ends.splice(0)) {
            end();
        }
    }

    /** Hands over all that is new, now. */
    handOver() {
        clearTimeout(this.timer);
        this.timer = undefined;
        quietly(() => this.handedOver());
    }

    private changed() {
        const now = sourcesNow();
        if (Array.from(this.had.keys()).some((name) => !now.has(name))) {
            this.soon();
        } else if (Array.from(now).some(([name, source]) => !this.isHad(name, source))) {
            this.timer ??= setTimeout(() => this.handOver(), LONGEST);
        }
    }

    /** Once the page has done what it is at, and before anything else happens. */
    private soon() {
        if (!this.isSoon) {
            this.isSoon = true;
            queueMicrotask(() => {
                this.isSoon = false;
                this.handOver();
            });
        }
    }

    private isHad(name: string, { from }: Source): boolean {
        const had = this.had.get(name);
        return had?.length === from.length && from.every((one, at) => one === had[at]);
    }

    private handedOver() {
        const now = sourcesNow();
        const left = Array.from(now).filter(
            ([name, source]) => !(this.isHad(name, source) || this.isTaken(now, name, source)),
        );
        for (const name of Array.from(this.had.keys())) {
            if (!now.has(name)) {
                this.gone(name);
            }
        }
        // What was removed may have made the room for them.
        const unkept = left.filter(([name, source]) => !this.isTaken(now, name, source));
        for (const [name] of unkept) {
            this.gone(name);
        }
        this.says(new Set(unkept.map(([name]) => name)));
    }

    /**
     * Hands over the place `name`, and says whether that is done: not where the app has no room for
     * its text, nor where anything is thrown, which is to keep no other place from being handed over.
     * One with nothing to keep after all is taken out of `now`.
     */
    private isTaken(now: Map<string, Source>, name: string, source: Source): boolean {
        // Tried again with each change until the app has it.
        this.had.set(name, []);
        try {
            const text = source.write();
            if (text === null) {
                now.delete(name);
            } else if (this.put(name, text)) {
                this.had.set(name, source.from);
            } else {
                return false;
            }
            return true;
        } catch {
            return false;
        }
    }

    /** Has the app keep `text` at the place `name`, if it has room for it. */
    private put(name: string, text: string): boolean {
        if (this.kept.get(name) === text) {
            return true;
        }
        if (!hasRoom(this.kept, name, text)) {
            return false;
        }
        this.app.keepDraft(name, text);
        this.kept.set(name, text);
        return true;
    }

    /** Has the app keep nothing at the place `name`; where that fails, it is tried again. */
    private gone(name: string) {
        quietly(() => {
            if (this.kept.has(name)) {
                this.app.keepDraft(name, null);
                this.kept.delete(name);
            }
            this.had.delete(name);
        });
    }

    private says(unkept: ReadonlySet<string>) {
        const before = useKept.getState().unkept;
        if (before.size !== unkept.size || Array.from(unkept).some((name) => !before.has(name))) {
            useKept.setState({ unkept });
        }
    }
}

let keeper: Keeper | null = null;

/** Hands the app at once what it does not have yet of what was typed; nothing where none keeps it. */
export function handOverDrafts() {
    keeper?.handOver();
}

/**
 * Takes back what the phone app around `api` kept of the page before, and hands it what is typed from
 * now on, until what this returns is called. To be called before React draws. Nothing in a browser,
 * nor in an app that keeps nothing. `page` says as it is hidden.
 */
export function keepDrafts(
    api: Api,
    page: Pick<Document, "addEventListener" | "removeEventListener" | "visibilityState">,
): () => void {
    const app = api.remote?.app;
    if (app === undefined) {
        return () => undefined;
    }
    const hidden = () => {
        if (page.visibilityState === "hidden") {
            handOverDrafts();
        }
    };
    const ends: (() => void)[] = [];
    const begin = () => {
        if (keeper !== null || !app.offers("drafts")) {
            return;
        }
        const taken = takenBack(app);
        keeper = new Keeper(app);
        app.takeDrafts();
        quietly(() => keeper?.follow());
        useKept.setState({ keeps: true });
        page.addEventListener("visibilitychange", hidden);
        ends.push(
            onceListed(() => {
                quietly(() => withoutUnlisted(taken.places));
                quietly(() => newWhereKept(taken.places));
                goOnWith(api, taken.unsettled);
            }),
        );
    };
    const unheard = app.onSaid(() => void quietly(begin));
    // In the sample it may have been said by now.
    if (app.said()) {
        quietly(begin);
    }
    return () => {
        unheard();
        for (const end of ends) {
            end();
        }
        page.removeEventListener("visibilitychange", hidden);
        keeper?.stop();
        keeper = null;
        useKept.setState(NOTHING_KEPT);
    };
}

/** Puts back what `app` kept, but for what cannot be read, and says what was put where. */
function takenBack(app: PhoneApp): { places: KeptPlace[]; unsettled: Unsettled[] } {
    const places: KeptPlace[] = [];
    const unsettled: Unsettled[] = [];
    for (const draft of app.drafts()) {
        quietly(() => {
            const back = putBack(draft);
            if (back !== null) {
                places.push(back.place);
                unsettled.push(...back.unsettled);
            }
        });
    }
    return { places, unsettled };
}

/** Calls `run` once the host has said what it lists: a host that has not answered says nothing. */
function onceListed(run: () => void): () => void {
    if (useStore.getState().load === "ready") {
        run();
        return () => undefined;
    }
    const stop = useStore.subscribe(({ load }) => {
        if (load === "ready") {
            stop();
            run();
        }
    });
    return stop;
}
