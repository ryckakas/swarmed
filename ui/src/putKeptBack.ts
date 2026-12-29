import { AnswerGone, AnswerLost, type Api, type AppDraft, NotSent } from "./api/client";
import type { Project } from "./api/types";
import { staysBack } from "./components/handOver";
import { reportStartFailed } from "./components/startTask";
import {
    canAskAfter,
    type KeptComments,
    type KeptMessage,
    type KeptNew,
    type KeptPlace,
    type KeptWords,
    type Mark,
    placeName,
    placeNamed,
    readComments,
    readMessage,
    readNew,
} from "./keptDrafts";
import { useKept } from "./keptNotes";
import {
    messageFoundOut,
    messageSought,
    messageStillSought,
    type Sending,
    useLostMessages,
} from "./lostMessages";
import { startLost, startsAnew } from "./lostStarts";
import { commentsGo, type GoingStart, startGoes, useOnTheirWay } from "./onTheirWay";
import { nothingWritten, tokensAgain } from "./pastes";
import { type NewPlace, placeKey, startHeld, wordsAt } from "./phoneNew";
import { asMaybeSent, onceNotSent, onceSent, type ReviewComment, withCommentsBack } from "./review";
import { type Draft, isEmpty, NO_DRAFT } from "./sending";
import { useStore } from "./store";
import { goOnTakingOut, useLeaving } from "./takeBack";
import { findSession } from "./tree";
import { linkUp } from "./tries";

// Puts back what the phone app kept of the page before this one (`keepDrafts.ts`), each text where it
// was typed, and goes on with what was on its way as that page ended.
//
// A text that went out may have arrived. It is back where it was, as after an answer that was lost
// while the page was there, and says that this is being found out: a message as `sought`
// (`lostMessages.ts`), New's words with Start held (`lostStarts.ts`), comments marked as maybe sent.
// Once the host has said what it lists, it is asked what came of the press. Only that settles it, or
// the conversation and the queue where the host cannot say. A press of long ago is not asked after:
// the host would have forgotten it, and say that it was not done (`canAskAfter`).

/** Goes on with something that was on its way, once the host has said what it lists. */
export type Unsettled = (api: Api) => Promise<void>;

/** What was put back at a place. */
interface PutBack {
    place: KeptPlace;
    unsettled: Unsettled[];
}

/** Puts `text` back at `place`; `null` where one of the two cannot be read, and is left alone. */
export function putBack({ place: name, text }: AppDraft): PutBack | null {
    const place = placeNamed(name);
    const unsettled = place === null ? null : putAt(place, text);
    return place === null || unsettled === null ? null : { place, unsettled };
}

function putAt(place: KeptPlace, text: string): Unsettled[] | null {
    switch (place.kind) {
        case "message": {
            const kept = readMessage(text);
            return kept && messageBack(place.sessionId, kept);
        }
        case "new-task":
        case "new-session": {
            const kept = readNew(text);
            return kept && newBack(place, kept);
        }
        case "comments": {
            const kept = readComments(text);
            return kept && commentsBack(place.taskId, kept);
        }
    }
}

/** The box that `kept` was, with its pastes and quotes behind tokens again. */
function boxOf({ text, files }: Pick<KeptWords, "text" | "files">): Draft {
    return { ...NO_DRAFT, text: tokensAgain(text), files };
}

/** A part of a box that is put back as a whole: with the tokens it has there, remembered with those. */
function partOf({ text, files }: Pick<KeptWords, "text" | "files">): Draft {
    return { ...NO_DRAFT, text: tokensAgain(text, nothingWritten()), files };
}

function photosNoted(place: KeptPlace, draft: Draft | undefined, photos: number) {
    if (draft !== undefined && photos > 0) {
        const gone = { [placeName(place)]: { draft, photos } };
        useKept.setState((kept) => ({ photosGone: { ...kept.photosGone, ...gone } }));
    }
}

function messageBack(id: number, kept: KeptMessage): Unsettled[] {
    useStore.getState().editDraft(id, boxOf(kept));
    // Each goes before what is there, so the first of them comes last.
    const unsettled = kept.sent.toReversed().map((sent): Unsettled => {
        const back = sent.inBox ? partOf(sent) : boxOf(sent);
        const { files, before, shown, press } = sent;
        const said = { text: sent.text.trim(), files, before, shown };
        const sending: Sending = press === null ? said : { ...said, press };
        const message = { sending, back, contexts: [] };
        (sent.inBox ? messageStillSought : messageSought)(id, message);
        return (api) => messageAskedAfter(api, id, back, press);
    });
    photosNoted({ kind: "message", sessionId: id }, useStore.getState().drafts[id], kept.photos);
    if (kept.leaving.length === 0) {
        return unsettled;
    }
    useLeaving.setState({ [id]: kept.leaving });
    const leaves: Unsettled = async (api) => {
        if ((useLeaving.getState()[id] ?? []).length > 0) {
            await goOnTakingOut(api, id);
        }
    };
    return [...unsettled, leaves];
}

async function messageAskedAfter(api: Api, id: number, back: Draft, press: Mark | null) {
    if (!useLostMessages.getState()[id]?.some((one) => one.back === back)) {
        return;
    }
    try {
        await cameOf(api, press);
        messageFoundOut(api, id, back, "there");
    } catch (error) {
        staysBack(id, back, error);
    }
}

/**
 * Settles as the call that went out by `press` would have; as one whose answer is lost where the
 * host cannot say, or is not to be asked any more. Asked again where there was no link all the while:
 * that says nothing of it.
 */
async function cameOf(api: Api, press: Mark | null): Promise<unknown> {
    const { remote } = api;
    while (remote !== undefined) {
        await linkUp();
        if (!canAskAfter(press, Date.now())) {
            break;
        }
        try {
            return await remote.askAfter(press);
        } catch (error) {
            const later = error instanceof AnswerLost && error.ask !== undefined;
            if (!later || remote.standing().up) {
                throw error;
            }
        }
    }
    throw new AnswerLost();
}

type NewKept = Extract<KeptPlace, { kind: "new-task" | "new-session" }>;

/** Where in New `place` is. A task alone says no repository, by which nothing is kept apart. */
function newPlaceOf(place: NewKept): NewPlace {
    return place.kind === "new-task" ? { home: place.project } : { home: "", task: place.taskId };
}

function newBack(kept: NewKept, { issue, pull, start, ...box }: KeptNew): Unsettled[] {
    const place = newPlaceOf(kept);
    const draft = boxOf(box);
    const { editNewWords, linkIssue, linkPull, noteStarted } = useStore.getState();
    editNewWords(place, draft);
    if (kept.kind === "new-task") {
        linkIssue(kept.project, issue);
        linkPull(kept.project, pull);
    }
    const state = useStore.getState();
    const there =
        kept.kind === "new-task"
            ? state.newTaskDrafts[kept.project]
            : state.newSessionDrafts[kept.taskId];
    photosNoted(kept, there, box.photos);
    if (start === null) {
        return [];
    }
    const { press, name, before } = start;
    const words = start.words.text === box.text ? draft : partOf(start.words);
    // Start is held from here on, as what New says of it is drawn.
    startGoes(placeKey(place), { press, name, before, words });
    noteStarted(place, { known: "sought", words });
    return [(api) => startAskedAfter(api, place)];
}

async function startAskedAfter(api: Api, at: NewPlace) {
    const start = useOnTheirWay.getState().starts[placeKey(at)];
    const place = start && listedPlace(at, useStore.getState().projects);
    if (!(start && place)) {
        return;
    }
    const { press, name, before, words } = start;
    const asked = name === null ? null : { name, at: press.at };
    try {
        await startLost(
            api,
            { place, words, before: new Set(before) },
            asked,
            lostAsOf(api, start),
        );
    } catch (error) {
        reportStartFailed(error);
        await useStore.getState().refresh(api);
    }
}

/** That the answer to `start` was lost, and how it can be asked for while the host still knows it. */
function lostAsOf(api: Api, { press }: GoingStart): AnswerLost {
    const ask = () =>
        api.remote && canAskAfter(press, Date.now())
            ? api.remote.askAfter(press)
            : Promise.reject(new AnswerLost());
    return new AnswerLost(canAskAfter(press, Date.now()) ? ask : undefined);
}

/**
 * Has New stand where its words were put back, of `places`: at a start it stands at the chats, where
 * nobody would look for them. Not where a place was chosen by now. With words at several, it is one
 * where they can still be started. To be called once the host has said what it lists, before which
 * New shows no place at all.
 */
export function newWhereKept(places: KeptPlace[]) {
    const state = useStore.getState();
    if (state.phoneNew !== null) {
        return;
    }
    const written = places.flatMap((place) => {
        const isNew = place.kind === "new-task" || place.kind === "new-session";
        const listed = isNew && listedPlace(newPlaceOf(place), state.projects);
        return listed && !isEmpty(wordsAt(state, listed)) ? [listed] : [];
    });
    const place = written.find((one) => !startHeld(state, one)) ?? written[0];
    if (place !== undefined) {
        useStore.setState({ phoneNew: place });
    }
}

/** `place` with the repository its task is of; `undefined` for one that is not listed. */
function listedPlace({ home, task }: NewPlace, projects: Project[]): NewPlace | undefined {
    if (task === undefined) {
        return { home };
    }
    const project = projects.find(({ tasks }) => tasks.some(({ id }) => id === task));
    return project && { home: project.name, task };
}

function setComments(taskId: number, change: (now: ReviewComment[]) => ReviewComment[]) {
    useStore.setState(({ reviews }) => {
        const { [taskId]: now = [], ...others } = reviews;
        const comments = change(now);
        return { reviews: comments.length === 0 ? others : { ...others, [taskId]: comments } };
    });
}

function commentsBack(taskId: number, { comments, sent }: KeptComments): Unsettled[] {
    const back = sent.flatMap((one) => asMaybeSent(one.comments));
    setComments(taskId, () => withCommentsBack(comments, back));
    return sent.map(({ press, comments: those }): Unsettled => {
        const going = commentsGo(taskId, { comments: those, press, back: true });
        return async (api) => {
            await commentsAskedAfter(api, taskId, those, press);
            going.over();
        };
    });
}

async function commentsAskedAfter(api: Api, taskId: number, sent: ReviewComment[], press: Mark) {
    try {
        await cameOf(api, press);
        setComments(taskId, (now) => onceSent(now, sent));
    } catch (error) {
        if (error instanceof AnswerLost || error instanceof AnswerGone) {
            // They stay marked as maybe sent: nobody can say more of them.
            return;
        }
        setComments(taskId, (now) => onceNotSent(now, sent));
        if (!(error instanceof NotSent)) {
            useStore.getState().report(error);
        }
    }
}

/** Goes on with what was on its way. What fails of it was said where it is. */
export function goOnWith(api: Api, unsettled: Unsettled[]) {
    for (const goOn of unsettled) {
        goOn(api).catch(() => undefined);
    }
}

/**
 * Drops what was put back at those of `places` that the host does not list any more, as text goes
 * that is in memory while its session, its task or its repository does. To be called once the host
 * has said what it lists. The store itself does so only of what it saw listed before.
 */
export function withoutUnlisted(places: KeptPlace[]) {
    const { projects, editDraft, editNewWords } = useStore.getState();
    const tasks = new Set(projects.flatMap((project) => project.tasks.map(({ id }) => id)));
    for (const place of places) {
        if (place.kind === "message" && findSession(projects, place.sessionId) === undefined) {
            useLeaving.setState({ [place.sessionId]: [] });
            editDraft(place.sessionId, NO_DRAFT);
        } else if (place.kind === "new-session" && !tasks.has(place.taskId)) {
            startsAnew(newPlaceOf(place));
            editNewWords(newPlaceOf(place), NO_DRAFT);
        } else if (place.kind === "comments" && !tasks.has(place.taskId)) {
            const { [place.taskId]: _, ...others } = useOnTheirWay.getState().comments;
            useOnTheirWay.setState({ comments: others });
            setComments(place.taskId, () => []);
        }
    }
}
