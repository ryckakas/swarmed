import { useEffect } from "react";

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
