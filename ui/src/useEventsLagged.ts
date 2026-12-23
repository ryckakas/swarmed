import { useEffect, useRef } from "react";
import { api } from "./api";

/**
 * Calls `heard` each time the window may have missed what was said (`onEventsLagged`): events
 * dropped in the app, and each new link to the Mac in a window elsewhere. Read as it is when
 * heard; nothing is heard once the component goes, however soon it comes after.
 */
export function useEventsLagged(heard: () => void) {
    const told = useRef(heard);
    told.current = heard;
    useEffect(() => {
        let live = true;
        const subscription = api.onEventsLagged(() => {
            if (live) {
                told.current();
            }
        });
        return () => {
            live = false;
            void subscription.then((unsubscribe) => unsubscribe());
        };
    }, []);
}
