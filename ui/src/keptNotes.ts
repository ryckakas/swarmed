import { create } from "zustand";
import { type KeptPlace, placeName } from "./keptDrafts";
import type { Draft } from "./sending";

// What the user is told of the texts the phone app keeps (`keepDrafts.ts`): in the box each is in,
// and in the line that a newer version waits (`unsentWaits.ts`). In a browser there is none of it.

interface Kept {
    /** Whether the app keeps what is typed, and has said what it had. */
    keeps: boolean;
    /** The places, by their names, whose text it does not keep, as that is too long. */
    unkept: ReadonlySet<string>;
    /**
     * How many pictures a text had as an earlier page wrote it, by the place's name, with the draft
     * that came back: said for as long as the box holds that very one.
     */
    photosGone: Readonly<Record<string, { draft: Draft; photos: number }>>;
}

export const NOTHING_KEPT: Kept = { keeps: false, unkept: new Set(), photosGone: {} };

export const useKept = create<Kept>(() => NOTHING_KEPT);

/** Said where a text is past what the app takes, or where all of them together are. */
export const TOO_LONG =
    "This is too long to be kept on the phone: it is gone if Android ends the app.";

/** The same of comments, over their buttons, where there is room for one short line. */
export const TOO_MUCH = "Too much to be kept: gone if Android ends the app.";

/** Said in a box whose text came back without its pictures. */
export function photosGoneSaid(photos: number): string {
    return photos === 1
        ? "The photo is gone, as only text is kept. Add it again."
        : `${photos} photos are gone, as only text is kept. Add them again.`;
}

/** How many pictures `draft`, which stands at the place `name`, came back without. */
export function photosGone(kept: Kept, name: string, draft: Draft | undefined): number {
    const gone = kept.photosGone[name];
    return gone !== undefined && gone.draft === draft ? gone.photos : 0;
}

/** Whether what is typed at `place` is not kept, as it is too long. */
export function useUnkept(place: KeptPlace): boolean {
    const name = placeName(place);
    return useKept((kept) => kept.unkept.has(name));
}

/** What the box at `place` says of what is kept of `draft` in it, or is not. */
export function useKeptNotes(place: KeptPlace, draft: Draft): string[] {
    const name = placeName(place);
    const tooLong = useUnkept(place);
    const photos = useKept((kept) => photosGone(kept, name, draft));
    return [...(photos > 0 ? [photosGoneSaid(photos)] : []), ...(tooLong ? [TOO_LONG] : [])];
}
