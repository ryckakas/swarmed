import {
    AnswerLost,
    LINK_UP,
    type LinkCause,
    LinkError,
    type LinkStanding,
    NotSent,
    type RemoteLink,
} from "./client";
import { changes } from "./linkStanding";

// The sample's link to its Mac, in a window elsewhere (`?remote`), which can be lost.
//
// With `?remote&link=silent` the Mac goes silent a few seconds after the page was opened, and with
// `?remote&link=offline` the phone has no network from then on, for good either way: Try again
// tries, and finds nothing. Three words sent in any session there lose it for a while (`LOSE`),
// after which everything is read again, as after a real loss:
//
// - `drop link`: once the turn ended, for ten seconds, in which nothing gets through.
// - `lose answer`: with the next thing pressed, which reaches the Mac; only its answer is lost.
// - `lose press`: the same, but what was pressed never reaches the Mac.

/** How long after the page was opened the link is lost with `?link=`. */
const OPENED_FOR = 3000;

/** How long a link lost by a word stays so, and how long a try at it takes. */
const LOST_FOR = 10_000;
const TRY = 1500;

/**
 * What changes something and is still not the next thing pressed: a session being read, which nobody
 * pressed, and a new task being named, which is over before the start that was pressed goes out.
 */
const PASSED_OVER: ReadonlySet<string> = new Set(["session_mark_read", "task_name_for"]);

/** What becomes of the next thing pressed. */
type Loses = "answer" | "press";

/** The words that lose the link, each with what the agent says it does. */
export const LOSE: Record<string, { said: string; next: Loses | null }> = {
    "drop link": { said: "The link to the Mac is lost in a moment.", next: null },
    "lose answer": {
        said: "The answer to the next thing you press is lost, and the link with it.",
        next: "answer",
    },
    "lose press": {
        said: "The next thing you press never reaches the Mac, and the link is lost with it.",
        next: "press",
    },
};

export class MockLink {
    private now: LinkStanding = LINK_UP;
    private next: Loses | null = null;
    /** Whether it is lost for good. */
    private gone = false;
    private timer: ReturnType<typeof setTimeout> | undefined;
    private readonly listeners = new Set<() => void>();
    private readonly lagged = new Set<() => void>();

    /** The part of `RemoteLink` that says how the link stands. */
    readonly standing: Pick<RemoteLink, "standing" | "onStanding" | "retry" | "whenSought"> = {
        standing: () => this.now,
        onStanding: (listener) => {
            this.listeners.add(listener);
            return () => this.listeners.delete(listener);
        },
        retry: () => {
            if (!(this.now.up || this.now.trying)) {
                this.attempt();
            }
        },
        // The sample's Mac is asked after no press.
        whenSought: () => undefined,
    };

    /** Loses it for good a little after the page was opened, where the address says so. */
    opened(search: string) {
        const kind = new URLSearchParams(search).get("link");
        if (kind === "offline" || kind === "silent") {
            setTimeout(() => {
                this.gone = true;
                this.down(kind);
            }, OPENED_FOR);
        }
    }

    /** Does what a word of `LOSE` says, once its turn is over. */
    lose(word: string) {
        this.next = LOSE[word]?.next ?? null;
        if (this.next === null) {
            this.drop();
        }
    }

    /** `answer`, over the link as it stands. */
    async call<T>(command: string, answer: () => Promise<T>): Promise<T> {
        const change = changes(command);
        if (!this.now.up) {
            throw change ? new NotSent() : new LinkError();
        }
        const lost = change && !PASSED_OVER.has(command) ? this.next : null;
        if (lost === null) {
            return answer();
        }
        this.next = null;
        // Lost before the Mac does it: what it then says of it is not heard.
        this.drop();
        if (lost === "answer") {
            await answer();
        }
        throw new AnswerLost();
    }

    /** `listener`, hearing nothing while there is no link. */
    heard<T>(listener: (said: T) => void): (said: T) => void {
        return (said) => {
            if (this.now.up) {
                listener(said);
            }
        };
    }

    /** `Api.onEventsLagged`. */
    readonly onLagged = async (listener: () => void) => {
        this.lagged.add(listener);
        return () => void this.lagged.delete(listener);
    };

    private drop() {
        this.down("silent");
        this.timer = setTimeout(() => this.attempt(), LOST_FOR);
    }

    private down(kind: LinkCause) {
        this.say({ up: false, kind, since: Date.now(), trying: false });
    }

    private attempt() {
        const { now } = this;
        if (now.up) {
            return;
        }
        clearTimeout(this.timer);
        this.say({ ...now, trying: true });
        this.timer = setTimeout(() => {
            if (this.gone) {
                this.say(now);
                return;
            }
            this.say(LINK_UP);
            // As `http.ts` does with each link it makes.
            for (const listener of this.lagged) {
                listener();
            }
        }, TRY);
    }

    private say(next: LinkStanding) {
        this.now = next;
        for (const listener of this.listeners) {
            listener();
        }
    }
}
