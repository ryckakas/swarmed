import { AnswerGone, AnswerLost, type Api, NotSent } from "./api/client";
import type { Project, Session, TaskStarted } from "./api/types";
import { isChats } from "./chats";
import { READ_AGAIN } from "./linkShown";
import { draftWithout } from "./lostMessages";
import { startGoes } from "./onTheirWay";
import { forgetTokens } from "./pastes";
import { type NewPlace, type NewStarted, NO_CHOICES, placeKey, wordsAt } from "./phoneNew";
import { type Draft, isEmpty } from "./sending";
import { useStore } from "./store";
import { bringBack } from "./takeBack";
import { findSession } from "./tree";
import { nextTry } from "./tries";

// Starts from the phone screens' New whose answer never came. The Mac goes on with what it was
// asked for when the link drops, so the task may be there, on its way, or never asked for at all.
// The words stay in the box meanwhile, and nothing starts them a second time. What is known is said
// by New (`NewStarted`).
//
// First the Mac is asked what came of the press (`api/presses.ts`), for as long as it takes, or
// until the words leave the box. Where it started it, the words leave the box, unless they were
// written on. Where it did not get it, it never will: they can be started again at once.
//
// Only where the Mac cannot say, as an older one, or one started again since, or where it got the
// press and does not say whether it started this or refused it, is the tree read again. Where the
// start is in it, the words leave the box. Where it is not, though it had the time to come
// (`WRITTEN_WITHIN`), they can be started again, and the tree goes on being watched, as it may still
// come.

/**
 * How long after a task was asked for a tree without it says nothing. The core writes a task down
 * last: before that it fetches from the remote and makes the worktree. Until then the start may be
 * well under way, and one offered again would make a second task. By the clock, as a phone that
 * sleeps counts no time by itself, and from when it was asked for, so that a link that was away for
 * longer costs no more waiting. Where the Mac said that it got it and no more, from then: it can say
 * so of a start that is still under way. A chat and a session in a task are written down at once.
 */
export const WRITTEN_WITHIN = 30_000;

/** One press on New's Start. */
export interface Press {
    place: NewPlace;
    /** What stood in the box as it was pressed. */
    words: Draft;
    /** What was there before it, by id: the tasks of its home, or the sessions of its task. */
    before: ReadonlySet<number>;
}

/** What a press asked the Mac for: a task or a chat. */
export interface Asked {
    name: string;
    /** When that went out, by the clock. */
    at: number;
}

/** A press whose answer was lost, with the task it asked for; `null` for a session in one. */
interface Lost {
    press: Press;
    asked: Asked | null;
    /** When the Mac said that it got it, and not what came of it, by the clock. */
    gotAt?: number;
}

/** The last lost start of each place, by `placeKey`, until it is known or given up. */
const lostAt = new Map<string, Lost>();

/**
 * Finds out what came of `press`, which `asked` for a task or a session and whose answer is lost as
 * `error` says, and has New say how that stands. Settled once it is known, or nobody waits for it
 * any more; rejects with the Mac's words where it had refused it.
 */
export async function startLost(
    api: Api,
    press: Press,
    asked: Asked | null,
    error: AnswerLost | AnswerGone,
): Promise<void> {
    const lost: Lost = { press, asked };
    lostAt.set(placeKey(press.place), lost);
    // Before anything is awaited, so that Start is held all along.
    noted(lost, error);
    const came = await cameOf(api, lost, error);
    if (!isWaitedFor(lost)) {
        return;
    }
    if (!("error" in came)) {
        await isThere(api, lost, came.session);
    } else if (came.error instanceof NotSent) {
        noted(lost, came.error);
    } else if (came.error instanceof AnswerLost || came.error instanceof AnswerGone) {
        if (came.error instanceof AnswerGone) {
            lost.gotAt = Date.now();
        }
        noted(lost, came.error);
        await lookedFor(api, lost);
    } else {
        startsAnew(press.place);
        throw came.error;
    }
}

/**
 * What the Mac says came of `lost`, of which nothing but `error` is known: the session it started,
 * or why there is none. Asked again and again while it may still say it.
 */
async function cameOf(
    api: Api,
    lost: Lost,
    error: unknown,
): Promise<{ session: number } | { error: unknown }> {
    let known = error;
    while (known instanceof AnswerLost && known.ask && isWaitedFor(lost)) {
        watched(api);
        try {
            return { session: sessionIn(await known.ask()) };
        } catch (still) {
            known = still;
        }
        if (known instanceof AnswerLost && known.ask) {
            await nextTry(READ_AGAIN);
        }
    }
    return { error: known };
}

/** The session a start answers with: a task's first, or the one made in a task. */
function sessionIn(answer: unknown): number {
    const made = answer as TaskStarted | Session;
    return "session" in made ? made.session.id : made.id;
}

/** Has New say how `lost` stands, of which the Mac says `error`. */
function noted({ press: { place, words } }: Lost, error: AnswerLost | AnswerGone | NotSent) {
    useStore.getState().noteStarted(place, { known: knownBy(error), words });
}

function knownBy(error: AnswerLost | AnswerGone | NotSent): Exclude<NewStarted["known"], "there"> {
    if (error instanceof AnswerGone) {
        return "gone";
    }
    if (error instanceof NotSent) {
        return "not_done";
    }
    return error.ask ? "sought" : "asked";
}

/** Forgets the lost start at `place`, and what New says of the last: it is started anew there. */
export function startsAnew(place: NewPlace) {
    lostAt.delete(placeKey(place));
    startGoes(placeKey(place), null);
    useStore.getState().noteStarted(place, null);
}

/** Reads the tree again as soon as that can be done, and until `lost` is settled by it. */
async function lookedFor(api: Api, lost: Lost) {
    for (let wait = 0; isWaitedFor(lost); wait = READ_AGAIN) {
        await nextTry(wait);
        // As the read begins: what is written down while it goes on may not be in it.
        const inTime = mayBeUnwritten(lost);
        // Read here and not by the store, which does not say whether a read of its own failed.
        const projects = await api.overview().catch(() => null);
        if (
            projects !== null &&
            isWaitedFor(lost) &&
            (await settled(api, lost, projects, inTime))
        ) {
            return;
        }
    }
}

/** Whether `lost` can be under way on the Mac with nothing of it written down so far. */
function mayBeUnwritten({ press, asked, gotAt }: Lost): boolean {
    if (asked === null || isChats(press.place.home)) {
        return false;
    }
    return Date.now() - (gotAt ?? asked.at) < WRITTEN_WITHIN;
}

/**
 * Settles `lost` by `projects`, and says whether it is: not while it is not there and may be
 * `unwritten`, unless its words were taken out of the box, which gives it up.
 */
async function settled(api: Api, lost: Lost, projects: Project[], unwritten: boolean) {
    const { place, words } = lost.press;
    const session = startedIn(projects, lost);
    if (session !== undefined) {
        await isThere(api, lost, session);
    } else if (isEmpty(wordsAt(useStore.getState(), place))) {
        startsAnew(place);
    } else if (unwritten) {
        return false;
    } else {
        useStore.getState().noteStarted(place, { known: "missing", words });
        watched(api);
    }
    return true;
}

function knownOf({ press }: Lost): NewStarted["known"] | undefined {
    return useStore.getState().newStarted[placeKey(press.place)]?.known;
}

function isWaitedFor(lost: Lost): boolean {
    return lostAt.get(placeKey(lost.press.place)) === lost;
}

/**
 * The session `projects` has of what `lost` asked for: a new task by its name, or the one the core
 * stepped on to where that was taken, or a new session of its task that no agent started. `null`
 * for a task with none, and `undefined` where nothing of it is there.
 */
function startedIn(projects: Project[], { press, asked }: Lost): number | null | undefined {
    const { place, before } = press;
    const tasks = projects.find((project) => project.name === place.home)?.tasks ?? [];
    if (asked === null) {
        const sessions = tasks.find((task) => task.id === place.task)?.sessions ?? [];
        return sessions.find(({ id, spawned }) => !(before.has(id) || spawned))?.id;
    }
    const made = tasks.filter((task) => !before.has(task.id) && steppedOnTo(task.name, asked.name));
    const task = made.find((one) => one.name === asked.name) ?? made[0];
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
    startGoes(placeKey(place), null);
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

/** Settles `lost`, which was not there, by the tree and the box as they are now. */
function lookedAtAgain(api: Api, lost: Lost) {
    const { place } = lost.press;
    const state = useStore.getState();
    const known = knownOf(lost);
    if (known === "asked" || known === "gone") {
        // Its own read is still to come.
        return;
    }
    // The Mac itself says what came of one it is asked about, and nothing comes of one it never got:
    // a task of the same name is another then.
    const session = known === "missing" ? startedIn(state.projects, lost) : undefined;
    if (session !== undefined) {
        void isThere(api, lost, session);
    } else if (isEmpty(wordsAt(state, place))) {
        // Taken out of the box by hand, or along to another place: it is given up here.
        startsAnew(place);
    }
}
