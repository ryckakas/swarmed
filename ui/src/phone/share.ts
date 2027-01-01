import { useEffect } from "react";
import { create } from "zustand";
import type { AppShare, AppShares, PhoneApp } from "../api/client";
import type { Layers } from "../back";
import { handOverDrafts } from "../keepDrafts";
import { untokened } from "../links";
import { type NewPlace, startHeld } from "../phoneNew";
import { withMessage } from "../pulls";
import { isMaking, NO_DRAFT } from "../sending";
import { useStore } from "../store";
import { type DraftPlace, newPlace, photoMaker, sessionPlace } from "./makePhotos";
import { showSession } from "./notices";
import { counted } from "./photos";

// Puts what other apps shared with the phone app (`PhoneApp.shares`) into a message that the user is
// writing. `ShareSheet.tsx` asks them which.
//
// - Any app on the phone can share something, without the user. So nothing here says that they did, and
//   it does nothing but fill a message box and show it: no message goes out, nothing is started and
//   nothing is answered. What the agent asks in that conversation stays as it was. The host only hears
//   what it hears of every conversation that is opened: that the user has seen and read it.
// - The text goes below what is typed there, never in its place, and it is text alone: what looks like
//   one of the box's own tokens names no file, no session and no pull request (`untokened`).
// - The page gets what is in a share once the user chose where it goes, and puts in all of it or
//   nothing. An image that nobody can read holds up none of the rest, and is told of. Where the app
//   gives an image no more, such as after a switch to another host, nothing is put in.
// - Before that, all is looked at once more: whether the sheet still asks about this very share, and
//   whether the place is still there. Reading many images can take a while.
// - The app deletes a share when the page says that it is placed. So that is said last, after the
//   photos were made smaller and the app was told of the text (`handOverDrafts`). If the page goes
//   before that, the app offers the share once more and says that it may be somewhere already.
// - As long as the sheet is open the app counts the share as being placed, also after something went
//   wrong: the user can choose another place there. Closed, the app keeps it and says that it waits.

/** Where a share goes: the message box of a session, or New's for what is started there. */
export type Goal = { session: number } | { place: NewPlace };

/** What the sheet asks about. Each change makes a new one, by which one that goes on is known. */
interface Asked {
    share: AppShare;
    /** Whether it is on its way to where the user wants it. */
    going: boolean;
    /** Why it did not get there. */
    problem: string | null;
}

export const useShare = create<{ asked: Asked | null }>(() => ({ asked: null }));

/** Of all in a share, what could be read. */
interface Things {
    text: string | null;
    images: Blob[];
    /** How many images could not be. */
    unread: number;
}

const NOTHING_LEFT = "None of it could be read, so there is nothing to put in. You can drop it.";
const DOOR_SHUT = "The phone app did not hand over all of it, so nothing was put in. Try again.";
const PLACE_GONE = "That is no longer there, so nothing was put in. Choose another place.";
const PLACE_HELD = "Something is just being started there, so nothing was put in.";

/** What waits, by its kind alone: what is in it nobody has looked at. */
export function whatWaits({ hasText, images, again }: AppShare): string {
    const pictures = images === 1 ? "an image" : counted(images, "image");
    const all = [...(hasText ? ["text"] : []), ...(images > 0 ? [pictures] : [])].join(" and ");
    const were = images > 1 || (hasText && images > 0) ? "were" : "was";
    const said = `${all.charAt(0).toUpperCase()}${all.slice(1)} ${were} shared from another app.`;
    return again ? `${said} You may have put it somewhere already.` : said;
}

function unreadSaid(images: number): string {
    return images === 1
        ? "An image from another app could not be read, and was left out."
        : `${images} images from another app could not be read, and were left out.`;
}

function now(): Asked | null {
    return useShare.getState().asked;
}

/** Has the sheet ask about each share that waits, over `layers`, until what this returns is called. */
export function asksWhere(shares: AppShares, layers: Layers): () => void {
    return shares.onShare((share) => {
        if (share === null) {
            useShare.setState({ asked: null });
        } else if (now()?.share.id !== share.id) {
            // First, as a sheet about another share puts that one off as it closes.
            layers.uncover();
            useShare.setState({ asked: { share, going: false, problem: null } });
        }
    });
}

/** The user turns away from the sheet, also while the share is on its way. */
export function closeShare(shares: AppShares) {
    answered(shares.later);
}

export function dropShare(shares: AppShares) {
    answered(shares.dropped);
}

/** Closes the sheet, and says `how` of the share it was about. */
function answered(how: (id: number) => void) {
    const asked = now();
    if (asked !== null) {
        useShare.setState({ asked: null });
        how(asked.share.id);
    }
}

/** Puts the share that is asked about where the user chose, and shows that. */
export async function putShare(shares: AppShares, layers: Layers, goal: Goal) {
    const asked = now();
    if (asked === null || asked.going) {
        return;
    }
    const { share } = asked;
    const going: Asked = { share, going: true, problem: null };
    useShare.setState({ asked: going });
    const isStill = () => now() === going;
    const things = await read(shares, share.id, isStill).catch(() => DOOR_SHUT);
    if (!isStill() || things === null) {
        return;
    }
    const problem = typeof things === "string" ? things : inTheWay(things, goal);
    if (typeof things === "string" || problem !== null) {
        useShare.setState({ asked: { share, going: false, problem } });
        return;
    }
    useShare.setState({ asked: null });
    await putIn(things, goal, layers);
    if (placeOf(goal).read() === null) {
        shares.later(share.id);
    } else {
        shares.placed(share.id);
    }
}

/** All that is in share `id`, its images one after the other; `null` once nobody waits for it. */
async function read(shares: AppShares, id: number, isStill: () => boolean): Promise<Things | null> {
    const content = await shares.take(id);
    if (content === null) {
        return null;
    }
    const things: Things = { text: content.text, images: [], unread: 0 };
    for (const address of content.images) {
        if (!isStill()) {
            return null;
        }
        // One at a time, as the app draws them.
        const image = await shares.image(address);
        if (image === null) {
            things.unread += 1;
        } else {
            things.images.push(image);
        }
    }
    return things;
}

function placeOf(goal: Goal): DraftPlace {
    return "session" in goal ? sessionPlace(goal.session) : newPlace(goal.place);
}

/** Why `things` cannot be put into `goal` now; `null` where they can. */
function inTheWay({ text, images }: Things, goal: Goal): string | null {
    if (text === null && images.length === 0) {
        return NOTHING_LEFT;
    }
    if (placeOf(goal).read() === null) {
        return PLACE_GONE;
    }
    // What is started there takes its words out of the box, whatever came to them since.
    const held = "place" in goal && startHeld(useStore.getState(), goal.place);
    return held ? PLACE_HELD : null;
}

/** Puts `things` into the box of `goal` and shows it, until the app was told of all that is kept. */
async function putIn({ text, images, unread }: Things, goal: Goal, layers: Layers) {
    const place = placeOf(goal);
    if (text !== null) {
        const typed = (place.read() ?? NO_DRAFT).text;
        place.change({ text: withMessage(typed, untokened(text)) });
    }
    photoMaker.add(place, images);
    const { report, showPhoneNew } = useStore.getState();
    if ("session" in goal) {
        showSession(goal.session, layers);
    } else {
        layers.uncover();
        showPhoneNew(goal.place, "stay");
    }
    if (unread > 0) {
        report(unreadSaid(unread));
    }
    await made(place);
    handOverDrafts();
}

/** Until no photo is made at `place` any more, or it is gone. */
function made(place: DraftPlace): Promise<void> {
    const isMade = () => !isMaking(place.read() ?? NO_DRAFT);
    return new Promise((done) => {
        if (isMade()) {
            done();
            return;
        }
        const unwatch = place.onChange(() => {
            if (isMade()) {
                unwatch();
                done();
            }
        });
    });
}

/** Has the sheet ask about what `app` was given by others. For the root of these screens alone. */
export function useShares(app: PhoneApp | undefined, layers: Layers) {
    useEffect(() => (app === undefined ? undefined : asksWhere(app.shares, layers)), [app, layers]);
}
