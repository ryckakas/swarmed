import { useStore } from "./store";

// When something that did not get through is tried again (`takeBack.ts`, `lostMessages.ts`): as
// soon as the link to the Mac is back, and never while it is down, where a try only fails.

/** Resolves once the link to the Mac is up, at once where it is. */
export function linkUp(): Promise<void> {
    return nextTry(0);
}

/**
 * Resolves in `ms` milliseconds; or, where the link to the Mac is down or goes down meanwhile, as
 * soon as it is back.
 */
export function nextTry(ms: number): Promise<void> {
    return new Promise((done) => {
        const over = () => {
            clearTimeout(timer);
            stop();
            done();
        };
        const timer = useStore.getState().link.up ? setTimeout(over, ms) : undefined;
        const stop = useStore.subscribe(({ link }, before) => {
            if (link.up && !before.link.up) {
                over();
            } else if (!link.up) {
                clearTimeout(timer);
            }
        });
    });
}
