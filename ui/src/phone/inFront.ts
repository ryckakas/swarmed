import { useLayoutEffect } from "react";
import { useCovered } from "../components/touch";

// Which tab is on screen with nothing over it, for what goes on after a press: a start, or a search
// result that the Mac has to reopen first. What that opens in the end comes up only there, and never
// under a finger that is on something else by now. Only what is drawn knows it, so no store has it.

/** The place New shows, by `placeKey`, or `SEARCH`; `null` while something lies over the tab. */
let inFront: string | null = null;

/** What Search is in front as: no place of New is kept by that. */
export const SEARCH = "#search";

/** Says that `what` is in front for as long as what calls this is drawn uncovered. */
export function useInFront(what: string) {
    const covered = useCovered();
    useLayoutEffect(() => {
        inFront = covered ? null : what;
        return () => {
            inFront = null;
        };
    }, [covered, what]);
}

export function isInFront(what: string): boolean {
    return inFront === what;
}
