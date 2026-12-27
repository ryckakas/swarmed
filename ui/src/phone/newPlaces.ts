import type { Project, Task } from "../api/types";
import { isChats, newTaskPlace, newTaskSays, placeName, repositoryChoices } from "../chats";
import type { RowKind } from "../components/TreeParts";
import { type NewPlace, type PhoneNewState, placeKey, wordsAt } from "../phoneNew";
import { isEmpty } from "../sending";
import type { Words } from "../wording";

// The places New can start something in, as it calls them and as its sheet lists them. Pure, so it
// can be tested.

/** One of the places in the sheet New's place is chosen in. */
export interface PlaceOffered {
    /** What it is known by (`placeKey`). */
    key: string;
    place: NewPlace;
    label: string;
    /** What of the user's is there, or on its way there; `null` for nothing. */
    note: string | null;
    kind: RowKind;
}

/** What New calls the place and its start, in the style's words. */
export function newSays(
    { place, task }: { place: NewPlace; task: Task | null },
    projects: Project[],
    words: Words,
) {
    if (task !== null) {
        return {
            placeholder: words.describeTask,
            hint: `Starts a ${words.session} in ${task.name}, beside those that are there.`,
            send: words.newSession,
        };
    }
    const { repository, group } = newTaskPlace(projects, place.home, null);
    return newTaskSays(words, repository, group);
}

/** What the row of New's place says: the task, or the repository or the group, or that it is none. */
export function placeSaid({ home }: NewPlace, task: Task | null, words: Words): string {
    if (task !== null) {
        return `${task.name} (${placeName(home, words)})`;
    }
    return isChats(home) ? words.noRepository : home;
}

/** The kind of the place called `home`, for its icon. */
export function kindOf(home: string, projects: Project[]): RowKind {
    if (isChats(home)) {
        return "chat";
    }
    return projects.some(({ name, group }) => group && name === home) ? "group" : "repository";
}

/**
 * Where something can be started: no repository, each repository and each group, as the window
 * offers them. Then the tasks a session is being started in, or has words typed for it: nothing
 * else would lead back to those. Any other task is chosen by the plus on its row in Tasks.
 */
export function placesOffered(
    state: PhoneNewState,
    shown: NewPlace,
    words: Words,
): { homes: PlaceOffered[]; tasks: PlaceOffered[] } {
    const { projects } = state;
    const offered = (place: NewPlace, label: string): PlaceOffered => ({
        key: placeKey(place),
        place,
        label,
        note: placeNote(state, place),
        kind: kindOf(place.home, projects),
    });
    const homes = repositoryChoices(projects, words.noRepository, words.terms.group);
    const tasks = projects.flatMap(({ name, tasks: all }) =>
        all.map((task) =>
            offered({ home: name, task: task.id }, placeSaid({ home: name }, task, words)),
        ),
    );
    return {
        homes: homes.map(([home, label]) => offered({ home }, label)),
        tasks: tasks.filter(({ key, note }) => note !== null || key === placeKey(shown)),
    };
}

function placeNote(state: PhoneNewState, place: NewPlace): string | null {
    const key = placeKey(place);
    if (state.creating[key] !== undefined) {
        return "Being started";
    }
    switch (state.newStarted[key]?.known) {
        case "sought":
        case "gone":
        case "asked":
            return "Not known yet whether it started";
        case "there":
            return "Started";
        default:
            return isEmpty(wordsAt(state, place)) ? null : "Holds words you typed";
    }
}
