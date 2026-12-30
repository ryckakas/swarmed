import {
    AnswerLost,
    LINK_UP,
    type LinkDown,
    LinkError,
    type LinkStanding,
    NotSent,
    type RemoteLink,
} from "./client";
import { changes } from "./linkStanding";
import { type Came, isPress, newKey, type Says, settledBy } from "./presses";

// The sample's link to its Mac, in a window elsewhere (`?remote`), which can be lost.
//
// With `?remote&link=silent` the Mac goes silent a few seconds after the page was opened, and with
// `?remote&link=offline` the phone has no network from then on, for good either way: Try again
// tries, and finds nothing. What only the phone app knows of its link goes the same way, with
// `connecting`, `no-relay`, `app-too-old` and `stopped` (`?remote&app&link=no-relay`). A few words
// sent in any session there lose it for a while (`LOSE`), after which everything is read again, as
// after a real loss:
//
// - `drop link`: once the turn ended, for ten seconds, in which nothing gets through.
// - `lose answer`: with the next thing pressed, which reaches the Mac; only its answer is lost. Once
//   the link is back the Mac says what it was.
// - `lose press`: the same, but what was pressed never reaches the Mac, which says so.
// - `lose answer gone`: as `lose answer`, but the Mac says only that it got it, and no longer what
//   came of it. The same after `lose refusal gone`, where it had refused it.
// - `lose answer unsaid`, `lose press unsaid`: as the first two, with an older Mac, which cannot say
//   what came of it.

/** How long after the page was opened the link is lost with `?link=`. */
const OPENED_FOR = 3000;

/** How long a link lost by a word stays so, and how long a try at it takes. */
const LOST_FOR = 10_000;
const TRY = 1500;

/** How the address can have the link lost, by the word for it there. */
const KINDS: readonly LinkDown[] = [
    "connecting",
    "offline",
    "no-relay",
    "app-too-old",
    "stopped",
    "silent",
];

/** What becomes of the next thing pressed, and what the Mac can say of it afterwards. */
interface Loses {
    /** Whether the Mac does it, and only its answer is lost: else it never gets there, or is refused. */
    done: boolean;
    says: "came" | "gone" | "nothing";
}

const ANSWER = "The answer to the next thing you press is lost, and the link with it.";
const FORGOTTEN = "The Mac got it, and no longer knows what came of it.";
const PRESS = "The next thing you press never reaches the Mac, and the link is lost with it.";
const OLDER = "This Mac is an older one, which cannot say what came of it.";

/** The words that lose the link, each with what the agent says it does. */
export const LOSE: Record<string, { said: string; next: Loses | null }> = {
    "drop link": { said: "The link to the Mac is lost in a moment.", next: null },
    "lose answer": { said: ANSWER, next: { done: true, says: "came" } },
    "lose press": { said: PRESS, next: { done: false, says: "came" } },
    "lose answer gone": {
        said: `${ANSWER} ${FORGOTTEN}`,
        next: { done: true, says: "gone" },
    },
    "lose refusal gone": {
        said: `The Mac refuses the next thing you press, and the link is lost with that. ${FORGOTTEN}`,
        next: { done: false, says: "gone" },
    },
    "lose answer unsaid": {
        said: `${ANSWER} ${OLDER}`,
        next: { done: true, says: "nothing" },
    },
    "lose press unsaid": {
        said: `${PRESS} ${OLDER}`,
        next: { done: false, says: "nothing" },
    },
};

/** What the sample's presses are meant for. */
const RUN = "sample";

export class MockLink {
    private now: LinkStanding = LINK_UP;
    private next: Loses | null = null;
    /** Whether it is lost for good. */
    private gone = false;
    private timer: ReturnType<typeof setTimeout> | undefined;
    private readonly listeners = new Set<() => void>();
    private readonly lagged = new Set<() => void>();

    /** The part of `RemoteLink` that says how the link stands. */
    readonly standing: Pick<RemoteLink, "standing" | "onStanding" | "retry"> = {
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
    };

    /** Loses it for good a little after the page was opened, where the address says so. */
    opened(search: string) {
        const asked = new URLSearchParams(search).get("link");
        const kind = KINDS.find((one) => one === asked);
        if (kind !== undefined) {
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

    /** `answer`, over the link as it stands; `says` hears of its name, and that it was lost. */
    async call<T>(command: string, answer: () => Promise<T>, says: Says): Promise<T> {
        if (!this.now.up) {
            throw changes(command) ? new NotSent() : new LinkError();
        }
        if (isPress(command)) {
            says.named({ command, key: newKey(), run: RUN });
        }
        const lost = isPress(command) ? this.next : null;
        if (lost === null) {
            return answer();
        }
        this.next = null;
        // Lost before the Mac does it: what it then says of it is not heard.
        this.drop();
        const came = lost.done ? await cameOf(answer) : NOT_DONE;
        if (lost.says === "nothing") {
            throw new AnswerLost();
        }
        says.sought();
        await this.back();
        return settledBy(command, lost.says === "gone" ? { press: "answer_gone" } : came) as T;
    }

    /** `RemoteLink.askAfter`: this Mac began with the page, so it got nothing of one before. */
    readonly askAfter: RemoteLink["askAfter"] = async ({ command }) => {
        await this.back();
        return settledBy(command, NOT_DONE);
    };

    /** Resolves once the link is up. */
    private back(): Promise<void> {
        return new Promise((done) => {
            const looked = () => {
                if (this.now.up) {
                    this.listeners.delete(looked);
                    done();
                }
            };
            this.listeners.add(looked);
            looked();
        });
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

    private down(kind: LinkDown) {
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

const NOT_DONE: Came = { press: "not_done" };

/** What the Mac keeps of a press it ran by `answer`: what that answered, or was refused with. */
async function cameOf(answer: () => Promise<unknown>): Promise<Came> {
    try {
        return { press: "done", status: 200, answer: (await answer()) ?? null };
    } catch (error) {
        const said = String(error).replace(/^Error: /, "");
        return { press: "done", status: 400, answer: { error: said } };
    }
}
