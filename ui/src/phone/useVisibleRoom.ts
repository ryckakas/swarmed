import { type CSSProperties, useSyncExternalStore } from "react";
import { type Room, visibleRoom } from "./visible";

/** The room there is now; all of the page where the browser does not say. */
function roomNow(): Room {
    const whole = document.documentElement.clientHeight;
    const seen = window.visualViewport;
    return seen ? visibleRoom(seen, whole) : { top: 0, height: whole };
}

function watched(changed: () => void): () => void {
    const seen = window.visualViewport;
    window.addEventListener("resize", changed);
    seen?.addEventListener("resize", changed);
    seen?.addEventListener("scroll", changed);
    return () => {
        window.removeEventListener("resize", changed);
        seen?.removeEventListener("resize", changed);
        seen?.removeEventListener("scroll", changed);
    };
}

/** Where the phone screens are drawn, following the on-screen keyboard (`visible.ts`). */
export function useVisibleRoom(): CSSProperties {
    // Two figures, not one object: a new object each time would have it drawn without end.
    const top = useSyncExternalStore(watched, () => roomNow().top);
    const height = useSyncExternalStore(watched, () => roomNow().height);
    return { top, height };
}
