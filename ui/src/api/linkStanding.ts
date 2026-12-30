import type { LinkDown, LinkStanding, Unsubscribe } from "./client";
import { LINK_UP } from "./client";

// How the link to the Mac stands (`LinkStanding`), and what keeps it: the tries at the Mac's
// events, one after the other, and the looks at a link that something speaks against. How a try is
// made and what the events say is `http.ts`'s.
//
// - The link is down from the first moment something speaks against it: the page comes back into
//   view, the network changes, a call fails, the events end. A phone may have been away for
//   minutes, and a link that died meanwhile still looks alive. One heard from a moment ago is only
//   asked about; any other is lost, and made anew at once.
// - Nothing that changes something goes out late (`press`): refused while the link is lost, and
//   dropped if it was lost since it was asked for, however long it waited behind another. A link
//   that is only asked about still carries it: what is typed in a terminal as the page comes back
//   into view must arrive, and mostly the Mac is there.
// - What is sent and not answered is given up once the Mac proved out of reach (`Host.giveUp`), and
//   not merely because the events ended: the Mac ends them whenever what it serves changes. But
//   once the next link is made it has a limit (`Host.overtaken`), as its answer may never come and
//   what runs in order waits for it.
// - A try that is refused proves the Mac out of reach as it began, and no later: the Mac may be
//   back before the refusal is here. So what was sent since is spared, with that limit from then
//   on, whatever becomes of the next try. One that ran into its own limit proves it to its end.
// - Whether this device is offline (`cause`) only names why a link is down. It never takes one
//   down: a Mac without a network still reaches itself. So a browser's word counts only once the Mac
//   is known to be out of reach. The phone app's counts at once: it is the app that holds the link
//   (`Transport.holdsLink`), and one that is only being made is not to read as no answer.
// - Times are the clock's own, which goes on while a phone sleeps; a page's own count may not.
//   `foundOut` is the one exception, and for that very reason: what is pressed right before a phone
//   is locked is lost the most often. By the clock its time would be over before the link is back,
//   and nobody would ask. So the page counts it (`afterRunning` in `presses.ts`).

/** How long the link waits for what, in milliseconds. Tests hand in their own. */
export interface LinkLimits {
    /** The events' silence after which the link counts as dead: three pings missed. */
    silence: number;
    /** A try at the link, until the Mac said what it serves. */
    attempt: number;
    /** The answer to whether the Mac is there. */
    answer: number;
    /** The next sign of life of a link just asked about, a little over the Mac's 15 s to a ping. */
    ping: number;
    /** How long ago a sign of life still says that a link may be alive. */
    recent: number;
    /** A try at least this old is taken for one that hangs, not for the one just asked for. */
    hangs: number;
    /** Finding out what came of a press, from when its answer was lost, as the page counts. */
    foundOut: number;
    /** From one question about a press that was not answered to the next. */
    askAgain: number;
}

export const LIMITS: LinkLimits = {
    silence: 45_000,
    attempt: 15_000,
    answer: 5000,
    ping: 20_000,
    recent: 20_000,
    hangs: 2000,
    foundOut: 60_000,
    askAgain: 1000,
};

/**
 * The commands that go through while the link is down, by name: they change nothing, or only what
 * this very window is shown and at which size, so that one answered late does no harm. The one
 * exception is `browser_show` (below). Any other command counts as a change, one the Mac serves
 * later too. Whether the Mac runs a command in order says nothing of this: `session_send` it does
 * not, and `roles` it does.
 */
const HARMLESS: ReadonlySet<string> = new Set([
    "overview",
    "agents",
    "roles",
    "accounts",
    "account_default",
    "settings",
    "config_problems",
    "custom_layout",
    "stylesheet",
    "terminal_config",
    "templates",
    "account_usages",
    "effort_default",
    "agent_setups",
    "environments",
    "environment_default",
    "branch_choices",
    "task_setup_log",
    "session_events",
    "session_queue",
    "session_reachable",
    "project_reachable",
    "slash_commands",
    "status_line",
    "sessions_search",
    "find",
    "sessions_closed",
    "session_descendants",
    "task_descendants_elsewhere",
    "session_image",
    "task_changes",
    "task_diff",
    "session_turns",
    "session_turn_changes",
    "session_turn_diff",
    "attachments_root",
    "session_elements",
    "browser_setup",
    "browser_state",
    "browser_console",
    "device_state",
    // What a frame of this window loads.
    "view_put",
    "view_rule",
    "app_put",
    // Asked as the page comes back into view, while the link is being looked at. A Browser pane
    // refused then says that it failed, and does not show itself again over the new link.
    //
    // `browser_show` also starts the task's Chrome where it does not run, so one that arrives late
    // can start it then. That is accepted: only a pane on screen asks, which has it started as it
    // opens anyway, and one nobody uses is stopped again, unless it has a window of its own.
    "browser_show",
    "browser_hide",
    "device_show",
    "device_hide",
    "terminal_resize",
    "claude_terminal_resize",
]);

/** Whether `command` changes something, and so is never sent late. */
export function changes(command: string): boolean {
    return !HARMLESS.has(command);
}

/** How the link stands, and who is told as that changes. Up until something speaks against it. */
export class Standing {
    private value: LinkStanding = LINK_UP;
    private heardAt = Date.now();
    /** Whether the link has to be made anew, and is not only asked about. */
    private lost = false;
    /** How often it was lost, by which a call knows whether it was since it was asked for. */
    private losses = 0;
    private readonly listeners = new Set<() => void>();

    /**
     * `cause` is what this device knows by itself of why the Mac is out of reach. With `atOnce` it
     * counts before the Mac is known to be.
     */
    constructor(
        private readonly cause: () => LinkDown | null,
        private readonly atOnce = false,
    ) {}

    now(): LinkStanding {
        return this.value;
    }

    on(listener: () => void): Unsubscribe {
        this.listeners.add(listener);
        return () => this.listeners.delete(listener);
    }

    /** The Mac gave a sign of life: a ping, or an answer to anything. */
    heard() {
        this.heardAt = Date.now();
    }

    heardWithin(ms: number): boolean {
        return Date.now() - this.heardAt < ms;
    }

    up() {
        this.lost = false;
        this.say(LINK_UP);
    }

    /** The link there is may be dead, and the Mac is asked whether it is. */
    asked() {
        this.sayDown({ trying: true, proven: false });
    }

    /**
     * The link is lost, and is tried right now or not. While the Mac is not known to be out of
     * reach (`proven` is false) a browser names nothing it knows by itself as the cause.
     */
    down(how: { trying: boolean; proven: boolean }) {
        if (!this.lost) {
            this.lost = true;
            this.losses += 1;
        }
        this.sayDown(how);
    }

    /** What says, for something asked for now, whether it may still be sent. */
    press(): () => boolean {
        const { lost, losses } = this;
        return () => !lost && this.losses === losses;
    }

    private sayDown({ trying, proven }: { trying: boolean; proven: boolean }) {
        const named = this.atOnce || proven || !this.value.up ? this.cause() : null;
        this.say({ up: false, kind: named ?? "silent", since: this.heardAt, trying });
    }

    private say(next: LinkStanding) {
        if (sameStanding(this.value, next)) {
            return;
        }
        this.value = next;
        for (const listener of this.listeners) {
            listener();
        }
    }
}

function sameStanding(one: LinkStanding, other: LinkStanding): boolean {
    if (one.up || other.up) {
        return one.up === other.up;
    }
    return one.kind === other.kind && one.since === other.since && one.trying === other.trying;
}

/** One try at the link, and the link itself once it is made. Ended by whoever says so, or a limit. */
export class Attempt {
    /** Whether the Mac answered at all, a refusal included. */
    answered = false;
    /** Whether the link was made: the Mac answered, and said what it serves. */
    made = false;
    /** Whether a limit ended it. */
    expired = false;
    /** Whether another was begun in its place, which then says how the link stands. */
    replaced = false;
    readonly began = Date.now();
    private readonly ended = new AbortController();
    private timer: ReturnType<typeof setTimeout> | undefined;

    get signal(): AbortSignal {
        return this.ended.signal;
    }

    get age(): number {
        return Date.now() - this.began;
    }

    /** Ends it in `ms` milliseconds, unless it is given longer by then. */
    lasts(ms: number) {
        clearTimeout(this.timer);
        this.timer = setTimeout(() => {
            this.expired = true;
            this.end();
        }, ms);
    }

    end() {
        clearTimeout(this.timer);
        this.ended.abort();
    }
}

/** How long what was sent over an earlier link still has for its answer, in milliseconds. */
export interface Overtaken {
    /** What only reads. */
    reads: number;
    /** What changes something. */
    changes: number;
}

/** What the keeper of the link needs of the Mac it leads to. */
export interface Host {
    /** Follows the Mac's events over `attempt` until they end; never rejects. */
    stream(attempt: Attempt): Promise<void>;
    /** Whether the Mac answers a question asked now. */
    answers(signal: AbortSignal): Promise<boolean>;
    /**
     * Gives up the calls sent before `when` and not answered, or all without it: the Mac was out of
     * reach then.
     */
    giveUp(when?: number): void;
    /**
     * What was sent by `when` may have gone the way of a link or a try that is no more, and never
     * be answered. Gives up what is not answered within `limits`.
     */
    overtaken(when: number, limits: Overtaken): void;
    /** Whether there is a Mac to ask: only one that knows this browser answers. */
    paired(): boolean;
    /** Resolves once this browser is paired. */
    untilPaired(): Promise<void>;
}

/** Keeps the link to a Mac for as long as the window lives, and knows how it stands. */
export class LinkKeeper {
    private following = false;
    private current: Attempt | null = null;
    /** Has the next try begin now, while the keeper waits for it. */
    private wake: (() => void) | null = null;
    /** Whether the next try is not to wait. */
    private hurried = false;
    /** The question under way whether the Mac is still there. */
    private looking: AbortController | null = null;
    /** Resolves once the last such question is answered, or needs no answer any more. */
    private verdict: Promise<void> = Promise.resolve();
    /** When a link or a try was last given up for another since one was made; 0 for never. */
    private replacedAt = 0;
    /** When one last ended by itself since then, though the Mac was there; 0 for never. */
    private endedAt = 0;

    constructor(
        private readonly host: Host,
        readonly standing: Standing,
        readonly limits: LinkLimits,
        private readonly retryIn: (attempt: number) => number,
        private readonly over: AbortSignal | undefined,
    ) {
        over?.addEventListener("abort", () => {
            this.looking?.abort();
            this.current?.end();
            this.wake?.();
        });
    }

    /**
     * Follows the Mac's events from the first call on: made again whenever they end or go quiet, a
     * little later each time, and waiting while the browser is not paired.
     */
    async follow(): Promise<void> {
        if (this.following) {
            return;
        }
        this.following = true;
        let tries = 0;
        while (!this.over?.aborted) {
            if (!this.host.paired()) {
                await this.host.untilPaired();
                continue;
            }
            const link = await this.tried();
            if (link.made) {
                tries = 0;
            }
            tries = (await this.pause(tries)) ? 0 : tries + 1;
        }
    }

    private async tried(): Promise<Attempt> {
        const link = new Attempt();
        link.lasts(this.limits.attempt);
        this.current = link;
        if (!this.standing.now().up) {
            this.standing.down({ trying: true, proven: true });
        }
        await this.host.stream(link);
        link.end();
        this.current = null;
        if (!link.replaced) {
            this.gone(link);
        }
        return link;
    }

    /** The link, or a try at it, ended by itself. */
    private gone(link: Attempt) {
        if (!this.host.paired() || this.over?.aborted) {
            // It is pairing that is missing, not the Mac.
            return;
        }
        this.looking?.abort();
        const refused = !(link.expired || link.answered);
        if (link.expired) {
            this.host.giveUp();
        } else if (refused) {
            const { silence } = this.limits;
            this.host.giveUp(link.began);
            this.host.overtaken(Date.now(), { reads: silence, changes: silence });
        } else {
            this.endedAt = Date.now();
        }
        this.standing.down({ trying: false, proven: link.expired || refused });
    }

    /** Waits before the next try, unless that was asked for: then says so. */
    private async pause(tries: number): Promise<boolean> {
        let asked = this.hurried;
        this.hurried = false;
        if (!(asked || this.over?.aborted)) {
            asked = await new Promise<boolean>((goOn) => {
                const timer = setTimeout(() => goOn(false), this.retryIn(tries));
                this.wake = () => {
                    clearTimeout(timer);
                    goOn(true);
                };
            });
            this.wake = null;
        }
        return asked;
    }

    /**
     * The link is made, and the Mac said what it serves. What was sent over one given up for it has
     * little time left: what only reads is asked again with the new link, but the answer to a
     * change may be on its way still, as to one pressed just before the phone was put away. Over
     * one that ended by itself the Mac mostly goes on with what it was asked.
     */
    made(link: Attempt) {
        link.made = true;
        this.alive(link);
        const { answer, silence } = this.limits;
        this.host.overtaken(this.replacedAt, { reads: 0, changes: answer });
        this.host.overtaken(this.endedAt, { reads: silence, changes: silence });
        this.replacedAt = 0;
        this.endedAt = 0;
        this.standing.up();
    }

    /** Something came over the link: it is alive, and stays so for a while. */
    alive(link: Attempt) {
        this.standing.heard();
        link.lasts(this.limits.silence);
    }

    /** The page is back in view, or the network changed: whatever was known is asked again. */
    readonly doubt = () => {
        if (!(this.following && this.host.paired())) {
            return;
        }
        if (this.current?.made && this.standing.heardWithin(this.limits.recent)) {
            this.standing.asked();
            this.verdict = this.look(this.current);
        } else {
            this.standing.down({ trying: true, proven: false });
            this.tryNow();
        }
    };

    /** Resolves once no question is under way whether the Mac is still there. */
    async looked(): Promise<void> {
        let last: Promise<void>;
        do {
            last = this.verdict;
            await last;
        } while (last !== this.verdict);
    }

    /** A call failed for want of the link, which was thought up: so is it? */
    callFailed() {
        if (!(this.standing.now().up && this.following)) {
            return;
        }
        if (this.current?.made) {
            this.doubt();
        } else {
            // The first try of the page, which is under way and tells.
            this.standing.down({ trying: true, proven: false });
        }
    }

    /**
     * `RemoteLink.retry`. One pressed again right after leaves the try it began alone. So does any
     * while the Mac is being asked whether it is there: asked anew each time, it would never be
     * told that it is not.
     */
    retry() {
        if (this.standing.now().up || this.looking !== null) {
            return;
        }
        if (this.current === null || this.current.age >= this.limits.hangs) {
            this.doubt();
        }
    }

    /** Asks whether the Mac is still there. If not, the link is made anew at once. */
    private async look(link: Attempt) {
        this.looking?.abort();
        const asking = new AbortController();
        this.looking = asking;
        const limit = setTimeout(() => asking.abort(), this.limits.answer);
        const there = await this.host.answers(asking.signal);
        clearTimeout(limit);
        if (this.looking !== asking) {
            return;
        }
        this.looking = null;
        if (this.current !== link) {
            return;
        }
        if (there) {
            this.standing.up();
            link.lasts(this.limits.ping);
            return;
        }
        this.host.giveUp();
        this.standing.down({ trying: true, proven: true });
        this.tryNow();
    }

    /** Begins a try now, in place of a link that is dead or a try that may hang. */
    private tryNow() {
        if (this.current === null) {
            this.wake?.();
            return;
        }
        this.hurried = true;
        this.replacedAt = Date.now();
        this.current.replaced = true;
        this.current.end();
    }
}
