import { createContext, useSyncExternalStore } from "react";
import { shallow } from "zustand/shallow";
import { KEYBOARD_GOES_MS, type Look, look } from "./visible";

/** What stands at the foot of the phone screens goes by this for its press guard (`footAt`). */
export const FootAt = createContext("");

/** The last look, kept for the next one, and the same object until something of it changes. */
let last: Look | null = null;
/** When a field was left last, on the page's own clock. */
let left = Number.NEGATIVE_INFINITY;

function lookNow(): Look {
    const { clientWidth: width, clientHeight: height } = document.documentElement;
    const inField = document.activeElement?.matches("input, textarea") ?? false;
    const typing = inField || performance.now() - left < KEYBOARD_GOES_MS;
    const now = look(last, { width, height, seen: window.visualViewport, typing });
    if (last === null || !shallow(last, now)) {
        last = now;
    }
    return last;
}

function watched(changed: () => void): () => void {
    const over = new AbortController();
    const { signal } = over;
    const seen = window.visualViewport;
    let gone: number | undefined;
    window.addEventListener("resize", changed, { signal });
    seen?.addEventListener("resize", changed, { signal });
    seen?.addEventListener("scroll", changed, { signal });
    document.addEventListener("focusin", changed, { signal });
    document.addEventListener(
        "focusout",
        () => {
            left = performance.now();
            window.clearTimeout(gone);
            // Nothing else tells that a room which stays this low is so without a keyboard.
            gone = window.setTimeout(() => {
                left = Number.NEGATIVE_INFINITY;
                changed();
            }, KEYBOARD_GOES_MS);
        },
        { signal },
    );
    return () => {
        over.abort();
        window.clearTimeout(gone);
    };
}

/** The room the phone screens are drawn in, following the on-screen keyboard (`visible.ts`). */
export function useVisibleRoom(): Look {
    return useSyncExternalStore(watched, lookNow);
}
