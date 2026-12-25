import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { api } from "../api";
import type { AgentEvent } from "../api/types";
import { useStore } from "../store";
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

/** What is known of a session's conversation, and the way to read it again once that failed. */
export interface Asking {
    asked: Asked;
    readAgain(): void;
}

/**
 * What a card knows of session `sessionId`'s conversation, read `when` it says (`readsWhen`), and
 * nothing read for `null`. All that says where the events come from is in here.
 *
 * They are the store's, which keeps them in step once they are read and forgets them with each new
 * link to the host: until they are read again, the card goes by the last it had, so that a request
 * does not go and come under a finger. A new link also has it try again what could not be read.
 */
export function useAsked(sessionId: number, when: "first" | "later" | null): Asking {
    const stored = useStore((state) => (when === null ? undefined : state.events[sessionId]));
    const followHistory = useStore((state) => state.followHistory);
    const [failed, setFailed] = useState(false);
    const readAgain = useCallback(() => setFailed(false), []);
    const last = useRef<AgentEvent[] | undefined>(undefined);
    useLayoutEffect(() => {
        last.current = stored ?? last.current;
    }, [stored]);
    const missing = when !== null && stored === undefined && !failed;
    useEffect(() => {
        if (!missing) {
            return;
        }
        let current = true;
        inTurn(() => followHistory(api, sessionId), when === "first").catch(() => {
            if (current) {
                setFailed(true);
            }
        });
        return () => {
            current = false;
        };
    }, [missing, sessionId, when, followHistory]);
    useEffect(() => {
        const listening = api.onEventsLagged(readAgain);
        return () => void listening.then((stop) => stop());
    }, [readAgain]);
    return { asked: askedNow(stored, failed, last.current), readAgain };
}

function askedNow(
    stored: AgentEvent[] | undefined,
    failed: boolean,
    last: AgentEvent[] | undefined,
): Asked {
    if (stored === undefined && failed) {
        return { state: "failed" };
    }
    const events = stored ?? last;
    return events === undefined ? { state: "reading" } : { state: "read", events };
}
