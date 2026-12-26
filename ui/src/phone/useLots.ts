import { useMemo } from "react";
import { useStore } from "../store";
import { findSession, findSessionHome } from "../tree";
import { type Lot, lotsOf } from "./lots";

/** The comments not sent yet on the changes of the task of session `sessionId` (`lots.ts`). */
export function useLots(sessionId: number): Lot[] {
    const projects = useStore((state) => state.projects);
    const reviews = useStore((state) => state.reviews);
    return useMemo(() => {
        const session = findSession(projects, sessionId);
        const home = session && findSessionHome(projects, session);
        return home ? lotsOf(projects, home, reviews) : [];
    }, [projects, reviews, sessionId]);
}
