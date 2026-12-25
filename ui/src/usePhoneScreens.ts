import { useSyncExternalStore } from "react";
import { api } from "./api";
import { showsPhoneScreens, suitsPhoneScreens, type WindowMeasured } from "./phoneScreens";
import { useStore } from "./store";

/** Whether what the device is used with first is a finger. */
const COARSE = "(pointer: coarse)";

/** This window, as it is now. */
function measured(): WindowMeasured {
    const { screen, document } = window;
    return {
        remote: api.remote !== undefined,
        // Not `innerWidth`, which grows with a page wider than the screen.
        width: document.documentElement.clientWidth,
        shortSide: Math.min(screen.width, screen.height),
        coarse: window.matchMedia(COARSE).matches,
    };
}

/** Calls `changed` whenever `measured` may answer otherwise, until what it returns is called. */
function watched(changed: () => void): () => void {
    const coarse = window.matchMedia(COARSE);
    window.addEventListener("resize", changed);
    coarse.addEventListener("change", changed);
    return () => {
        window.removeEventListener("resize", changed);
        coarse.removeEventListener("change", changed);
    };
}

/** Whether the phone screens suit this window, whichever screens it shows. */
export function useSuitsPhone(): boolean {
    return useSyncExternalStore(
        watched,
        () => suitsPhoneScreens(measured()),
        () => false,
    );
}

/**
 * Whether this window shows the phone screens now, by its size and what the user chose in it;
 * with `always` it shows nothing else.
 */
export function usePhoneScreens(always: boolean): boolean {
    const full = useStore((state) => state.fullWindow);
    return useSyncExternalStore(
        watched,
        () => showsPhoneScreens({ ...measured(), always, full }),
        () => false,
    );
}
