import { useCallback, useEffect, useLayoutEffect, useState } from "react";
import { api } from "../api";
import type { AgentEvent } from "../api/types";
import { useStore } from "../store";
import { useEventsLagged } from "../useEventsLagged";
import type { Asked } from "./waiting";

/** The reads under way of what sessions ask, which every other read waits for. */
const asking = new Set<Promise<void>>();

/**
 * Runs `read` in its turn, so that on a slow network what can be answered is there first: at once
 * if it is for a session that asks (`first`), else once no such read is under way.
 */
export async function inTurn(read: () => Promise<void>, first: boolean): Promise<void> {
    if (!first) {
        await Promise.allSettled(asking);
        return read();
    }
    const reading = read();
    asking.add(reading);
    try {
        await reading;
    } finally {
        asking.delete(reading);
    }
}

/** What is known of what a session waits on, and the way to read it again once that failed. */
export interface Asking {
    asked: Asked;
    readAgain(): void;
}

/** What a card keeps from one moment to the next of what it read. */
export interface Kept {
    /** What the session waited on when that was last known. */
    last: AgentEvent[] | undefined;
    /** Whether reading it failed since. */
    failed: boolean;
}

export const NOTHING_KEPT: Kept = { last: undefined, failed: false };

/**
 * What a card keeps once it reads `when` it says and `stored` is known. Nothing while it reads
 * nothing: what its session waited on is settled then, and must not stand there as open once the
 * session asks again, nor a read that failed keep the next request from being read.
 */
export function keptAfter(
    kept: Kept,
    when: "first" | "later" | null,
    stored: AgentEvent[] | undefined,
): Kept {
    if (when === null) {
        return NOTHING_KEPT;
    }
    if (stored === undefined || (stored === kept.last && !kept.failed)) {
        return kept;
    }
    return { last: stored, failed: false };
}

/**
 * What is known of what a session waits on: the last a card kept, until it is read again. One that
 * failed is told in its place, but not while the link is down (`up`): that is told already, and what
 * was loaded stays.
 */
export function askedNow(stored: AgentEvent[] | undefined, kept: Kept, up: boolean): Asked {
    const events = stored ?? kept.last;
    if (stored === undefined && kept.failed && (up || events === undefined)) {
        return { state: "failed" };
    }
    return events === undefined ? { state: "reading" } : { state: "read", events };
}

/**
 * What a card knows of what session `sessionId` waits on, read `when` it says (`readsWhen`), and
 * nothing read for `null`. All that says where the events come from is in here.
 *
 * They are the few that say it, as a whole conversation is hundreds of times as large and a card
 * shows none of the rest; or the conversation's, where that was opened. The store keeps either in
 * step once it is read, and forgets both with each new link to the host: until they are read again,
 * the card goes by the last it had, so that a request does not go and come under a finger
 * (`keptAfter`). What could not be read is tried again then, and once the link is up.
 */
export function useAsked(sessionId: number, when: "first" | "later" | null): Asking {
    const stored = useStore((state) =>
        when === null ? undefined : (state.events[sessionId] ?? state.asked[sessionId]?.events),
    );
    const followAsked = useStore((state) => state.followAsked);
    const [before, setKept] = useState(NOTHING_KEPT);
    // Settled as it is drawn, not after: nothing it should have forgotten is on screen for a frame.
    const kept = keptAfter(before, when, stored);
    if (kept !== before) {
        setKept(kept);
    }
    const readAgain = useCallback(() => setKept(({ last }) => ({ last, failed: false })), []);
    const missing = when !== null && stored === undefined && !kept.failed;
    useEffect(() => {
        if (!missing) {
            return;
        }
        let current = true;
        inTurn(() => followAsked(api, sessionId), when === "first").catch(() => {
            if (current) {
                setKept(({ last }) => ({ last, failed: true }));
            }
        });
        return () => {
            current = false;
        };
    }, [missing, sessionId, when, followAsked]);
    useEventsLagged(readAgain);
    const up = useStore((state) => state.link.up);
    // Before it is painted, or what failed would be told for a moment as the link is up.
    useLayoutEffect(() => {
        if (up) {
            readAgain();
        }
    }, [up, readAgain]);
    return { asked: askedNow(stored, kept, up), readAgain };
}
