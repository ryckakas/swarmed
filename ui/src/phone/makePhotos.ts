// Makes the photos added to a message smaller, one after the other for the whole page, since one
// alone can take what memory a phone's browser has. `photos.ts` says how small, `pixels.ts` draws.
//
// A photo belongs to the draft it was added to, wherever the user has gone since, and that draft
// alone says whether it is still wanted: it is in `Draft.making` from the moment it is picked, and
// one taken out of there, or whose draft went with its session, is given up and never added. So a
// photo can come late, but never to another message, nor bring back a draft that is gone.

import { api } from "../api";
import type { Project } from "../api/types";
import { CHATS } from "../chats";
import { imageSource, type OtherFormat, type PhotoInMaking } from "../images";
import { type NewPlace, placeKey, wordsAt } from "../phoneNew";
import { type Draft, NO_DRAFT } from "../sending";
import { useStore } from "../store";
import { findSession } from "../tree";
import {
    brokenSaid,
    fitting,
    hasRoom,
    lateSaid,
    noLongerMade,
    noRoomSaid,
    sessionGoneSaid,
    stepAt,
    toMake,
    USUAL_MAX_BODY,
    unopenedSaid,
    withDrawn,
} from "./photos";
import { type Made, type MakeSmaller, makeSmaller } from "./pixels";

/** Where a draft is kept, which photos are added to. */
export interface DraftPlace {
    /** Tells it apart from every other place. */
    key: string;
    /** What stands there now; `null` once the place itself is gone. */
    read(): Draft | null;
    change(change: Partial<Draft>): void;
    /** Calls `listener` whenever `read` may say something else, until what it returns is called. */
    onChange(listener: () => void): () => void;
}

/** The message box of session `id`. */
export function sessionPlace(id: number): DraftPlace {
    return {
        key: `session ${id}`,
        read: () => {
            const { projects, drafts } = useStore.getState();
            return findSession(projects, id) === undefined ? null : (drafts[id] ?? NO_DRAFT);
        },
        change: (change) => useStore.getState().editDraft(id, change),
        onChange: (listener) => useStore.subscribe(listener),
    };
}

/** New's box for what is started at `place`. */
export function newPlace(place: NewPlace): DraftPlace {
    return {
        key: `new ${placeKey(place)}`,
        read: () => {
            const state = useStore.getState();
            return isThere(state.projects, place) ? wordsAt(state, place) : null;
        },
        change: (change) => useStore.getState().editNewWords(place, change),
        onChange: (listener) => useStore.subscribe(listener),
    };
}

/** Whether something can be started at `place` still. A chat always can. */
function isThere(projects: Project[], { home, task }: NewPlace): boolean {
    const tasks = projects.find(({ name }) => name === home)?.tasks;
    return task === undefined
        ? home === CHATS || tasks !== undefined
        : (tasks?.some(({ id }) => id === task) ?? false);
}

/** The most bytes the call may hold that a message's images go in. */
export function callLimit(): number {
    return api.remote?.maxBody() ?? USUAL_MAX_BODY;
}

/** The next photo to draw: a file just picked, or one drawn before, by its `data:` address. */
interface Job {
    id: number;
    step: number;
    photo: Blob | string;
}

/** What came of one go at a place, from its first photo until nothing is left to draw there. */
interface Round {
    /** The photos put into the draft, the only ones it may leave out again. */
    added: Set<number>;
    unopened: (OtherFormat | null)[];
    late: number;
    noRoom: number;
    /** What went wrong, and how many photos were still to be added then. */
    broken: { error: unknown; count: number } | null;
}

function sameOnes(ones: PhotoInMaking[], others: PhotoInMaking[]): boolean {
    return ones.length === others.length && ones.every(({ id }, at) => others[at]?.id === id);
}

/** Whether `draft` still waits for what `job` draws: one drawn before has to be there still. */
function isWanted(draft: Draft | null, { id, photo }: Job): draft is Draft {
    const waits = draft?.making?.some((one) => one.id === id) ?? false;
    const there = draft?.images.some((image) => image.photo?.id === id) ?? false;
    return waits && (there || typeof photo !== "string");
}

/** See the top of this file. */
export class PhotoMaker {
    /** The files picked and not drawn yet, by their photo, with the place each goes to. */
    private readonly files = new Map<number, { file: Blob; place: string }>();
    /** The places with something to make, the first of which is worked at. */
    private readonly places: DraftPlace[] = [];
    private count = 0;

    constructor(
        private readonly make: MakeSmaller,
        private readonly maxBody: () => number,
        private readonly say: (words: string) => void,
    ) {}

    /** Adds the photos in `files` to the draft at `place`, where they have their room at once. */
    add(place: DraftPlace, files: Blob[]) {
        const draft = place.read();
        if (files.length === 0) {
            return;
        }
        if (draft === null) {
            this.say(sessionGoneSaid(files.length));
            return;
        }
        const added = files.map((file) => {
            this.count += 1;
            this.files.set(this.count, { file, place: place.key });
            return { id: this.count };
        });
        place.change({ making: [...(draft.making ?? []), ...added] });
        this.workAt(place);
    }

    /** Makes the photos at `place` smaller again, if something else there left them too little room. */
    refit(place: DraftPlace) {
        const draft = place.read();
        if (draft !== null && toMake(draft, this.maxBody()).again.length > 0) {
            this.workAt(place);
        }
    }

    private workAt(place: DraftPlace) {
        if (this.places.some(({ key }) => key === place.key)) {
            return;
        }
        this.places.push(place);
        if (this.places.length === 1) {
            void this.work(place);
        }
    }

    /**
     * Makes all that waits at `place`, the first of the places, then goes on with the next. Whatever
     * goes wrong ends the work at this place alone: no other would ever get its photos otherwise, and
     * Send would stay off.
     */
    private async work(place: DraftPlace) {
        const round: Round = { added: new Set(), unopened: [], late: 0, noRoom: 0, broken: null };
        try {
            let job = this.next(place, (draft) => draft, round);
            while (job) {
                const drawn = job;
                const made = await this.drawn(place, drawn);
                job = this.next(place, (draft) => this.withMade(draft, drawn, made, round), round);
                this.files.delete(drawn.id);
            }
        } catch (error) {
            this.giveUp(place, error, round);
        } finally {
            // With nothing awaited since, so that whatever is added from now on starts it anew.
            this.places.shift();
            this.forget(place);
            const [following] = this.places;
            if (following) {
                void this.work(following);
            }
            this.saidOf(round);
        }
    }

    /**
     * Changes the draft at `place` as `after` says, and returns what to draw next for it, or `null`.
     * All that is left to make is said in the same change, and what is too much left out in it: the
     * message can be sent from the moment nothing is left.
     */
    private next(place: DraftPlace, after: (draft: Draft) => Draft, round: Round): Job | null {
        const before = place.read();
        if (before === null) {
            return null;
        }
        const draft = after(before);
        const { step, again, fresh } = toMake(draft, this.maxBody());
        // One without a file was to be made smaller again, and was drawn on by hand meanwhile.
        const picked = fresh.filter(({ id }) => this.files.has(id));
        const making = [...again.map(({ photo }) => ({ id: photo.id })), ...picked];
        const images =
            making.length > 0 ? draft.images : fitting(draft, round.added, this.maxBody());
        round.noRoom += draft.images.length - images.length;
        if (images !== before.images || !sameOnes(making, before.making ?? [])) {
            place.change({ images, making: making.length > 0 ? making : undefined });
        }
        const [image] = again;
        if (image) {
            return { id: image.photo.id, step, photo: imageSource(image) };
        }
        const [one] = picked;
        const file = one && this.files.get(one.id)?.file;
        return file ? { id: one.id, step, photo: file } : null;
    }

    /** Draws the photo of `job`, given up as soon as the draft at `place` no longer waits for it. */
    private async drawn(place: DraftPlace, job: Job): Promise<Made> {
        const givenUp = new AbortController();
        const unwatch = place.onChange(() => {
            if (!isWanted(place.read(), job)) {
                givenUp.abort();
            }
        });
        try {
            return await this.make(job.photo, stepAt(job.step), givenUp.signal);
        } finally {
            unwatch();
        }
    }

    /** `draft` with what was `made` of the photo of `job`, if it still waits for it. */
    private withMade(draft: Draft, job: Job, made: Made, round: Round): Draft {
        const { id, step, photo } = job;
        if (!isWanted(draft, job)) {
            return draft;
        }
        const fresh = typeof photo !== "string";
        if (!("data" in made)) {
            if (fresh && "late" in made) {
                round.late += 1;
            } else if (fresh && "unopened" in made) {
                round.unopened.push(made.unopened);
            }
            return { ...draft, ...withDrawn(draft, id, null, step) };
        }
        if (fresh && !hasRoom(draft, made, step, this.maxBody())) {
            // Nor for those after it, which came last.
            const rest = toMake(draft, this.maxBody()).fresh.map((one) => one.id);
            round.noRoom += rest.length;
            return { ...draft, ...noLongerMade(draft, rest) };
        }
        if (fresh) {
            round.added.add(id);
        }
        return { ...draft, ...withDrawn(draft, id, made, step) };
    }

    /** Has the draft at `place` wait for nothing more, after `error`. What it has by then stays. */
    private giveUp(place: DraftPlace, error: unknown, round: Round) {
        round.broken = { error, count: 0 };
        const draft = place.read();
        if (draft !== null) {
            const left = (draft.making ?? []).filter(({ id }) => this.files.has(id));
            round.broken.count = left.length;
            place.change({ making: undefined });
        }
    }

    /** Lets go of the files of `place` that were taken off before their turn came. */
    private forget({ key }: DraftPlace) {
        for (const [id, { place }] of this.files) {
            if (place === key) {
                this.files.delete(id);
            }
        }
    }

    private saidOf({ unopened, late, noRoom, broken }: Round) {
        const said = [
            unopened.length > 0 ? unopenedSaid(unopened) : null,
            late > 0 ? lateSaid(late) : null,
            noRoom > 0 ? noRoomSaid(noRoom) : null,
            broken && brokenSaid(broken.count, broken.error),
        ].filter((words) => words !== null);
        if (said.length > 0) {
            this.say(said.join("\n"));
        }
    }
}

/** The page's own. */
export const photoMaker = new PhotoMaker(makeSmaller, callLimit, (words) =>
    useStore.getState().report(words),
);
