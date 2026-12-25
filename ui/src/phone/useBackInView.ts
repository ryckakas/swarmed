import { useEffect } from "react";

/**
 * Calls `act` once the page has been in view for `ms` milliseconds on end: put away, it begins
 * anew as the page comes back. Returns what stops it.
 */
export function onceSeenFor(ms: number, act: () => void): () => void {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const stop = () => {
        clearTimeout(timer);
        document.removeEventListener("visibilitychange", begin);
    };
    const begin = () => {
        clearTimeout(timer);
        if (document.visibilityState === "visible") {
            timer = setTimeout(() => {
                stop();
                act();
            }, ms);
        }
    };
    document.addEventListener("visibilitychange", begin);
    begin();
    return stop;
}

/**
 * Calls `onBack` as the page comes back into view, as the phone is taken out again. The link has
 * heard of it before (`browserTransport`), so `state.link` is down already while it is looked at.
 */
export function useBackInView(onBack: () => void) {
    useEffect(() => {
        const look = () => {
            if (document.visibilityState === "visible") {
                onBack();
            }
        };
        document.addEventListener("visibilitychange", look);
        return () => document.removeEventListener("visibilitychange", look);
    }, [onBack]);
}
