import { useStore } from "../store";

// That the user is in the phone's photo chooser or its camera, which hands what is picked to the very
// page that opened it: so the page is not to load itself for a newer version meanwhile
// (`newerUi.ts`), though nothing in it may be unsent. A browser before Chrome 113 does not say that
// the chooser was closed with nothing picked. So it counts as closed a while after the page is in
// front again, which leaves a phone the time to hand over what was picked.

/** How long after the page is in front again a chooser that said nothing counts as closed. */
export const SAID_BY = 60_000;

/** What tells that the page is in front of the user again; a touch, where nothing else does. */
const IN_FRONT = ["visibilitychange", "focus", "pointerdown"] as const;

/** Ends what the last `choosing` began. */
let end: () => void = () => undefined;

/** Notes that a chooser opens now, in place of any before. Returns what says that it is closed. */
export function choosing(): () => void {
    end();
    let timer: ReturnType<typeof setTimeout> | undefined;
    const over = new AbortController();
    const closed = () => {
        if (!over.signal.aborted) {
            over.abort();
            clearTimeout(timer);
            useStore.setState({ choosingPhotos: false });
        }
    };
    const looked = () => {
        // Hidden again, as by the camera that the chooser led to, it is waited for anew.
        clearTimeout(timer);
        timer = document.visibilityState === "hidden" ? undefined : setTimeout(closed, SAID_BY);
    };
    for (const sign of IN_FRONT) {
        window.addEventListener(sign, looked, { signal: over.signal });
    }
    useStore.setState({ choosingPhotos: true });
    end = closed;
    return closed;
}
