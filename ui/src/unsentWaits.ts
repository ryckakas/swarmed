import type { Project } from "./api/types";
import { membersOf } from "./groups";
import { type KeptPlace, placeName } from "./keptDrafts";
import type { useKept } from "./keptNotes";
import { NEW_TAB, type NewPlace, placeKey, placeShown } from "./phoneNew";
import { type Draft, isMaking } from "./sending";
import { findSession, findSessionHome } from "./tree";
import { type UnsentPlace, type UnsentState, unsentPlaces } from "./unsent";

// What a page that would load itself for a newer version waits for (`newerUi.ts`), and what of it
// loading would lose. In a browser that is all that is unsent. The phone app keeps text for the next
// page (`keepDrafts.ts`), which then has it all the same: there a page waits for what is not kept,
// wherever it is, and for what is on the screen, as nobody is to lose the box they are writing in
// from under their fingers. Pure, of what it is handed alone.

/** What loading the page again loses of the places it waits for: the worst of them. */
export type Loss = "text" | "photos" | "nothing";

/** From the worst on. */
const LOSSES: readonly Loss[] = ["text", "photos", "nothing"];

/** What of the store tells what is unsent, and what of it is on the phone's screen. */
export interface WaitsState extends UnsentState {
    projects: Project[];
    selectedSessionId: number | null;
    phoneTab: string | null;
    phoneNew: NewPlace | null;
}

type Kept = Pick<ReturnType<typeof useKept.getState>, "keeps" | "unkept">;

/** Where the page waits, and what loading it now would lose there. */
export interface Waits {
    places: UnsentPlace[];
    loses: Loss;
}

/** The place the app keeps the text of `place` at; `null` for a kind that it keeps none of. */
function keptAt(place: UnsentPlace): KeptPlace | null {
    switch (place.kind) {
        case "message":
            return { kind: "message", sessionId: place.sessionId };
        case "comments":
            return { kind: "comments", taskId: place.taskId };
        case "new-session":
            return { kind: "new-session", taskId: place.taskId };
        case "new-task":
            return { kind: "new-task", project: place.project };
        default:
            return null;
    }
}

/** The box at `place`, which may hold pictures; none for comments, which hold words alone. */
function boxAt(state: WaitsState, place: KeptPlace): Draft | undefined {
    switch (place.kind) {
        case "message":
            return state.drafts[place.sessionId];
        case "new-session":
            return state.newSessionDrafts[place.taskId];
        case "new-task":
            return state.newTaskDrafts[place.project];
        default:
            return undefined;
    }
}

/** What loading the page now loses at `place`. */
function lostAt(state: WaitsState, kept: Kept, place: UnsentPlace): Loss {
    const at = keptAt(place);
    if (at === null || !kept.keeps || kept.unkept.has(placeName(at))) {
        return "text";
    }
    const box = boxAt(state, at);
    return box && (box.images.length > 0 || isMaking(box)) ? "photos" : "nothing";
}

/** The tasks whose lines are commented on beside session `sessionId`: its own, or a group's. */
function tasksBeside(projects: Project[], sessionId: number): number[] {
    const session = findSession(projects, sessionId);
    const home = session && findSessionHome(projects, session);
    return home
        ? [home.task.id, ...membersOf(projects, home.task.id).map(({ task }) => task.id)]
        : [];
}

/** Whether `place` is on the phone's screen: in the open conversation, or in New while it shows. */
function isOnScreen(state: WaitsState, place: UnsentPlace): boolean {
    const { projects, selectedSessionId: shown } = state;
    if (place.kind === "message") {
        return place.sessionId === shown;
    }
    if (place.kind === "comments") {
        return shown !== null && tasksBeside(projects, shown).includes(place.taskId);
    }
    if (shown !== null || state.phoneTab !== NEW_TAB) {
        return false;
    }
    const at = placeKey(placeShown(state.phoneNew, projects));
    return "taskId" in place
        ? at === placeKey({ home: "", task: place.taskId })
        : "project" in place && at === placeKey({ home: place.project });
}

/** Where a page that would load itself waits, with what `kept` says that the phone app keeps. */
export function unsentWaits(state: WaitsState, kept: Kept): Waits {
    const all = unsentPlaces(state).map((place) => ({ place, loses: lostAt(state, kept, place) }));
    const waits = all.filter(({ place, loses }) => loses !== "nothing" || isOnScreen(state, place));
    return {
        places: waits.map(({ place }) => place),
        loses: LOSSES.find((loss) => waits.some(({ loses }) => loses === loss)) ?? "nothing",
    };
}
