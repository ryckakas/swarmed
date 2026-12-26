// Makes the photos added to a message smaller, one after the other for the whole page, since one
// alone can take what memory a phone's browser has. `photos.ts` says how small, `pixels.ts` draws.
//
// A photo belongs to the draft it was added to, wherever the user has gone since, and that draft
// alone says whether it is still wanted: it is in `Draft.making` from the moment it is picked, and
// one taken out of there, or whose draft went with its session, is given up and never added. So a
// photo can come late, but never to another message, nor bring back a draft that is gone.

import { api } from "../api";
import { imageSource, type OtherFormat, type PhotoInMaking } from "../images";
import { type Draft, NO_DRAFT } from "../sending";
import { useStore } from "../store";
import { findSession } from "../tree";
import {
    hasRoom,
    noLongerMade,
    noRoomSaid,
    sessionGoneSaid,
    stepAt,
    toMake,
    USUAL_MAX_BODY,
    unopenedSaid,
    withDrawn,
} from "./photos";
import { type MakeSmaller, makeSmaller } from "./pixels";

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

/** The photos that were not added. */
interface Refused {
    unopened: (OtherFormat | null)[];
    noRoom: number;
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
            void this.work();
        }
    }

    private async work() {
        for (let [place] = this.places; place; [place] = this.places) {
            const refused: Refused = { unopened: [], noRoom: 0 };
            for (let job = this.next(place); job; job = this.next(place)) {
                await this.done(place, job, refused);
            }
            // With nothing awaited since, so that whatever is added from now on starts it anew.
            this.places.shift();
            this.forget(place);
            this.saidOf(refused);
        }
    }

    /** What to draw next for `place`, whose draft then says all that is left to make; or `null`. */
    private next(place: DraftPlace): Job | null {
        const draft = place.read();
        if (draft === null) {
            return null;
        }
        const { step, again, fresh } = toMake(draft, this.maxBody());
        // One without a file was to be made smaller again, and was drawn on by hand meanwhile.
        const picked = fresh.filter(({ id }) => this.files.has(id));
        const making = [...again.map(({ photo }) => ({ id: photo.id })), ...picked];
        if (!sameOnes(making, draft.making ?? [])) {
            place.change({ making: making.length > 0 ? making : undefined });
        }
        const [image] = again;
        if (image) {
            return { id: image.photo.id, step, photo: imageSource(image) };
        }
        const [one] = picked;
        const file = one && this.files.get(one.id)?.file;
        return file ? { id: one.id, step, photo: file } : null;
    }

    /** Draws the photo of `job` and puts it into the draft at `place`, if it still waits for it. */
    private async done(place: DraftPlace, job: Job, refused: Refused) {
        const { id, step, photo } = job;
        const givenUp = new AbortController();
        const unwatch = place.onChange(() => {
            if (!isWanted(place.read(), job)) {
                givenUp.abort();
            }
        });
        const made = await this.make(photo, stepAt(step), givenUp.signal);
        unwatch();
        this.files.delete(id);
        const draft = place.read();
        if (!isWanted(draft, job)) {
            return;
        }
        if ("unopened" in made) {
            if (typeof photo !== "string") {
                refused.unopened.push(made.unopened);
            }
            place.change(withDrawn(draft, id, null, step));
            return;
        }
        if (typeof photo !== "string" && !hasRoom(draft, made, step, this.maxBody())) {
            // Nor for those after it, which came last.
            const rest = toMake(draft, this.maxBody()).fresh.map((one) => one.id);
            refused.noRoom += rest.length;
            place.change(noLongerMade(draft, rest));
            return;
        }
        place.change(withDrawn(draft, id, made, step));
    }

    /** Lets go of the files of `place` that were taken off before their turn came. */
    private forget({ key }: DraftPlace) {
        for (const [id, { place }] of this.files) {
            if (place === key) {
                this.files.delete(id);
            }
        }
    }

    private saidOf({ unopened, noRoom }: Refused) {
        const said = [
            unopened.length > 0 ? unopenedSaid(unopened) : null,
            noRoom > 0 ? noRoomSaid(noRoom) : null,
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
