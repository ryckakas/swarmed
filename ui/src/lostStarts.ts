import type { Api } from "./api/client";
import type { Project } from "./api/types";
import { READ_AGAIN } from "./linkShown";
import { draftWithout } from "./lostMessages";
import { forgetTokens } from "./pastes";
import { type NewPlace, NO_CHOICES, placeKey, wordsAt } from "./phoneNew";
import { type Draft, isEmpty } from "./sending";
import { useStore } from "./store";
import { bringBack } from "./takeBack";
import { findSession } from "./tree";
import { nextTry } from "./tries";

// Starts from the phone screens' New whose answer never came. The Mac goes on with what it was
// asked for when the link drops, so the task may be there, on its way, or never asked for at all.
// The words stay in the box meanwhile. Once the Mac can be reached the tree is read again. Where
// the start is in it, the words leave the box, unless they were written on. Where it is not, they
// can be started again, and the tree goes on being watched, as it may still come: setting a task
// up takes a while. What is known is said by New (`NewStarted`).

/** One press on New's Start. */
export interface Press {
    place: NewPlace;
    /** What stood in the box as it was pressed. */
    words: Draft;
    /** What was there before it, by id: the tasks of its home, or the sessions of its task. */
    before: ReadonlySet<number>;
    // #859 has the phone send a key with each press, so that the Mac starts nothing twice. It
    // belongs here: this object is made once a press, and never for a second one.
}

/** A press whose answer was lost, with the name it asked for; `null` for a session. */
interface Lost {
    press: Press;
    name: string | null;
}

/** The last lost start of each place, by `placeKey`, until it is known or given up. */
const lostAt = new Map<string, Lost>();

/** Looks for what `press` asked for under `name`, whose answer was lost, and has New say so. */
export function startLost(api: Api, press: Press, name: string | null) {
    const lost = { press, name };
    lostAt.set(placeKey(press.place), lost);
    useStore.getState().noteStarted(press.place, { known: "asked", words: press.words });
    void lookedFor(api, lost);
}

/** Forgets the lost start at `place`, and what New says of the last: it is started anew there. */
export function startsAnew(place: NewPlace) {
    lostAt.delete(placeKey(place));
    useStore.getState().noteStarted(place, null);
}

/** Reads the tree again as soon as that can be done, and settles `lost` by it. */
async function lookedFor(api: Api, lost: Lost) {
    let projects: Project[] | null = null;
    // Read here and not by the store, which does not say whether a read of its own failed.
    for (let wait = 0; projects === null; wait = READ_AGAIN) {
        await nextTry(wait);
        projects = await api.overview().catch(() => null);
    }
    if (!isWaitedFor(lost)) {
        return;
    }
    const { place, words } = lost.press;
    const session = startedIn(projects, lost);
    if (session !== undefined) {
        await isThere(api, lost, session);
    } else if (isEmpty(wordsAt(useStore.getState(), place))) {
        startsAnew(place);
    } else {
        useStore.getState().noteStarted(place, { known: "missing", words });
        watched(api);
    }
}

function isWaitedFor(lost: Lost): boolean {
    return lostAt.get(placeKey(lost.press.place)) === lost;
}

/**
 * The session `projects` has of what `lost` asked for: a new task by its name, or the one the core
 * stepped on to where that was taken, or a new session of its task that no agent started. `null`
 * for a task with none, and `undefined` where nothing of it is there.
 */
function startedIn(projects: Project[], { press, name }: Lost): number | null | undefined {
    const { place, before } = press;
    const tasks = projects.find((project) => project.name === place.home)?.tasks ?? [];
    if (name === null) {
        const sessions = tasks.find((task) => task.id === place.task)?.sessions ?? [];
        return sessions.find(({ id, spawned }) => !(before.has(id) || spawned))?.id;
    }
    const made = tasks.filter((task) => !before.has(task.id) && steppedOnTo(task.name, name));
    const task = made.find((one) => one.name === name) ?? made[0];
    return task && (task.sessions[0]?.id ?? null);
}

/** Whether a task called `name` can be the one asked for as `asked`: that, or `asked-2` and so on. */
function steppedOnTo(name: string, asked: string): boolean {
    return name === asked || (name.startsWith(asked) && /^-\d+$/.test(name.slice(asked.length)));
}

/**
 * The Mac started `lost` after all, as `session`. The words of a session in a task were still to
 * be sent then: they go into its message box, to be sent from there by hand.
 */
async function isThere(api: Api, lost: Lost, session: number | null) {
    const { place, words } = lost.press;
    lostAt.delete(placeKey(place));
    const left = wordsLeave(lost.press);
    const unsent = place.task !== undefined && left;
    if (unsent && session !== null) {
        bringBack(session, words);
    }
    if (place.task === undefined && left) {
        forgetTokens(words.text);
    }
    useStore.getState().noteStarted(place, { known: "there", session, lost: true, unsent });
    if (findSession(useStore.getState().projects, session) === undefined) {
        await useStore.getState().refresh(api);
    }
}

/**
 * Takes what `press` started out of its box, unless that was written on since: whether it did.
 * With it goes what was chosen for it, so that the next starts on the host's defaults again.
 */
export function wordsLeave({ place, words }: Press): boolean {
    const { editNewWords, chooseNew, takeLink, linkIssue, linkPull } = useStore.getState();
    const left = draftWithout(wordsAt(useStore.getState(), place), words);
    if (left === null) {
        return false;
    }
    editNewWords(place, left);
    if (isEmpty(left)) {
        chooseNew(place, NO_CHOICES);
    }
    if (place.task === undefined) {
        takeLink(place.home, "dismiss");
        linkIssue(place.home, null);
        linkPull(place.home, null);
    }
    return true;
}

let unwatch: (() => void) | null = null;

/** Follows the tree and the boxes for as long as a lost start may still come. */
function watched(api: Api) {
    unwatch ??= useStore.subscribe((state, before) => {
        if (
            state.projects === before.projects &&
            state.newTaskDrafts === before.newTaskDrafts &&
            state.newSessionDrafts === before.newSessionDrafts
        ) {
            return;
        }
        for (const lost of lostAt.values()) {
            lookedAtAgain(api, lost);
        }
        if (lostAt.size === 0) {
            unwatch?.();
            unwatch = null;
        }
    });
}

/** Settles `lost`, which was not there, by the tree as it is now. */
function lookedAtAgain(api: Api, lost: Lost) {
    const { place } = lost.press;
    const state = useStore.getState();
    if (state.newStarted[placeKey(place)]?.known === "asked") {
        // Its own read is still to come.
        return;
    }
    const session = startedIn(state.projects, lost);
    if (session !== undefined) {
        void isThere(api, lost, session);
    } else if (isEmpty(wordsAt(state, place))) {
        // Taken out of the box by hand, or along to another place: it is given up here.
        startsAnew(place);
    }
}
