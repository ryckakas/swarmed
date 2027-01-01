// How small the photos of a message are made, and what is said of them. A phone's photo is often
// larger than all of a message may be, since its images go to the Mac in one call that holds no more
// than `RemoteLink.maxBody`. So each photo is drawn anew, at the first of a few steps at which all of
// the message's photos fit. They share one step, so that none is sharp at the cost of another. How
// large they will be is estimated first, and corrected by what each came to. A photo only ever goes
// down a step, as what was left out of it does not come back.
//
// An image that was pasted, or a photo drawn on since, only takes room here and is never changed. At
// the last step a photo can just about be read: what does not fit then is not added, and that is said.
// Some come out much larger than estimated even there, so what they came to has the last word.
// Everything here is pure. `makePhotos.ts` does it, and `pixels.ts` draws.

import type { Size } from "../drawing";
import { type OtherFormat, type PastedImage, type PhotoInMaking, withImages } from "../images";
import { type Draft, isMaking } from "../sending";

/** How small a photo is made. */
export interface Step {
    /** The most pixels it keeps. */
    pixels: number;
    /** How well it is kept as a JPEG, from 0 to 1. */
    quality: number;
    /** About how many bytes a photo of that many pixels then takes. */
    bytes: number;
}

/** The steps, from the best to the smallest at which what a photo shows can still be read. */
export const STEPS: readonly [Step, ...Step[]] = [
    { pixels: 5_000_000, quality: 0.85, bytes: 1_500_000 },
    { pixels: 3_200_000, quality: 0.82, bytes: 850_000 },
    { pixels: 2_000_000, quality: 0.8, bytes: 500_000 },
    { pixels: 1_200_000, quality: 0.75, bytes: 280_000 },
];

export const LAST_STEP = STEPS.length - 1;

/** The step at place `at`, the last one for any after it. */
export function stepAt(at: number): Step {
    return STEPS[Math.min(at, LAST_STEP)] ?? STEPS[0];
}

/** No short side is made shorter than this: a long screenshot is as wide as its words need. */
const SHORT_SIDE = 720;

/** No side is longer than this, whatever becomes of the other. */
const LONG_SIDE = 8000;

/** How large an image of `size` is drawn at `step`: never larger than it is. */
export function sizeAt({ width, height }: Size, step: Step): Size {
    const [short, long] = [Math.min(width, height), Math.max(width, height)];
    const byArea = Math.sqrt(step.pixels / (width * height));
    const scale = Math.min(1, Math.max(byArea, SHORT_SIDE / short), LONG_SIDE / long);
    const drawn = (side: number) => Math.max(1, Math.round(side * scale));
    return { width: drawn(width), height: drawn(height) };
}

/** The most a call may hold where the Mac does not say it, as an older one: what it always took. */
export const USUAL_MAX_BODY = 8 * 1024 * 1024;

/** Left free in the call for all that is no image. */
const REST_OF_CALL = 64 * 1024;

/** What an image takes in the call besides its base64: its quotes and a comma. */
const AROUND = 3;

/** How much of the call an image of `bytes` bytes takes, in base64. */
export function inCall(bytes: number): number {
    return 4 * Math.ceil(bytes / 3) + AROUND;
}

function taken({ data }: Pick<PastedImage, "data">): number {
    return data.length + AROUND;
}

function sum(numbers: number[]): number {
    return numbers.reduce((total, one) => total + one, 0);
}

type MadePhoto = PastedImage & Required<Pick<PastedImage, "photo">>;

function isPhoto(image: PastedImage): image is MadePhoto {
    return image.photo !== undefined;
}

/** How much of the call `draft` leaves its photos, which is less than nothing once it is over. */
function roomFor({ images }: Draft, maxBody: number): number {
    return maxBody - REST_OF_CALL - sum(images.filter((image) => !isPhoto(image)).map(taken));
}

/** How many bytes a photo of `size` takes at the step at place `at`, by the figures of `STEPS`. */
function expected(size: Size, at: number): number {
    const step = stepAt(at);
    const { width, height } = sizeAt(size, step);
    return (step.bytes / step.pixels) * width * height;
}

/**
 * How much of the call `image` takes at the step at place `at`: what it takes by now, or less by as
 * much as a photo usually does. One with a lot to see in it stays larger than most that way.
 */
function takenAt(image: MadePhoto, at: number): number {
    const { step, size } = image.photo;
    return at <= step ? taken(image) : (taken(image) * expected(size, at)) / expected(size, step);
}

/** What is still to be made of a draft's photos. */
export interface ToMake {
    /** The step they all share, by its place in `STEPS`. */
    step: number;
    /** Those there already that are to be made smaller again. */
    again: MadePhoto[];
    /** Those that are not there yet. */
    fresh: PhotoInMaking[];
}

/** What is still to be made for `draft`, which goes in a call of at most `maxBody` bytes. */
export function toMake(draft: Draft, maxBody: number): ToMake {
    const photos = draft.images.filter(isPhoto);
    const made = new Set(photos.map(({ photo }) => photo.id));
    const fresh = (draft.making ?? []).filter(({ id }) => !made.has(id));
    const room = roomFor(draft, maxBody);
    const fits = (at: number) =>
        sum(photos.map((image) => takenAt(image, at))) + fresh.length * inCall(stepAt(at).bytes) <=
        room;
    let step = Math.max(0, ...photos.map(({ photo }) => photo.step));
    while (step < LAST_STEP && !fits(step)) {
        step += 1;
    }
    return { step, again: photos.filter(({ photo }) => photo.step < step), fresh };
}

/** A photo as it was drawn: a JPEG in base64, and how large it is. */
export interface Drawn {
    data: string;
    size: Size;
}

/**
 * Whether a new photo, `drawn` at the step at place `step`, can go into `draft`. Before the last step
 * it always can, as all are made smaller again if it was too much.
 */
export function hasRoom(draft: Draft, drawn: Drawn, step: number, maxBody: number): boolean {
    const photos = sum(draft.images.filter(isPhoto).map(taken));
    return step < LAST_STEP || photos + taken(drawn) <= roomFor(draft, maxBody);
}

/**
 * The images of `draft` once nothing is left to be made for it. Where they are too much for the call,
 * the last of the photos `added` just now are left out until the others fit. One that was there before
 * stays, as does whatever else is there, even if it is still too much then.
 */
export function fitting(draft: Draft, added: ReadonlySet<number>, maxBody: number): PastedImage[] {
    const { images } = draft;
    let over = sum(images.filter(isPhoto).map(taken)) - roomFor(draft, maxBody);
    const kept = images.toReversed().filter((image) => {
        if (over <= 0 || !isPhoto(image) || !added.has(image.photo.id)) {
            return true;
        }
        over -= taken(image);
        return false;
    });
    return kept.length === images.length ? images : kept.toReversed();
}

/** Those of `making` that are none of `ids`. */
function without(making: PhotoInMaking[] | undefined, ids: number[]): Pick<Draft, "making"> {
    const left = (making ?? []).filter(({ id }) => !ids.includes(id));
    return { making: left.length > 0 ? left : undefined };
}

/** What changes in `draft` as the photos `ids` are no longer waited for. */
export function noLongerMade(draft: Draft, ids: number[]): Partial<Draft> {
    return without(draft.making, ids);
}

/**
 * What changes in `draft` once photo `id` was drawn at the step at place `step`: a new one takes the
 * place it held behind the images, one made smaller again its own. That one stays as it is where it
 * could not be drawn (`null`), or came out no smaller, and counts as done.
 */
export function withDrawn(
    draft: Draft,
    id: number,
    drawn: Drawn | null,
    step: number,
): Partial<Draft> {
    const left = without(draft.making, [id]);
    if (draft.images.some(({ photo }) => photo?.id === id)) {
        const images = draft.images.map((image) => {
            if (!isPhoto(image) || image.photo.id !== id) {
                return image;
            }
            const smaller = drawn !== null && drawn.data.length < image.data.length;
            const { data, size } = smaller ? drawn : { data: image.data, size: image.photo.size };
            return { ...image, data, photo: { id, step, size } };
        });
        return { images, ...left };
    }
    if (drawn === null) {
        return left;
    }
    const { data, size } = drawn;
    const photo = { id, step, size };
    return { images: withImages(draft.images, [{ format: "jpeg", data, photo }]), ...left };
}

/** What changes in `draft` as the user takes `image` off it, or a photo that is being made. */
export function takenOff(draft: Draft, image: PastedImage | PhotoInMaking): Partial<Draft> {
    if (!("key" in image)) {
        return without(draft.making, [image.id]);
    }
    const images = draft.images.filter(({ key }) => key !== image.key);
    return image.photo === undefined
        ? { images }
        : { images, ...without(draft.making, [image.photo.id]) };
}

export function counted(count: number, one: string): string {
    return `${count} ${one}${count === 1 ? "" : "s"}`;
}

/** Megabytes, to one place: "2.1". */
function megabytes(bytes: number): string {
    return (bytes / 1_000_000).toFixed(1);
}

/** How many bytes `inBase64` characters of base64 stand for. */
function decoded(inBase64: number): number {
    return (inBase64 / 4) * 3;
}

/**
 * What is said under the images of `draft` while it has photos: how many are being made, then how
 * much of a message they all take, pasted images too. `null` without a photo.
 */
export function photosSaid(draft: Draft, maxBody: number): string | null {
    const { images, making = [] } = draft;
    if (isMaking(draft)) {
        return `Making ${counted(making.length, "photo")} smaller…`;
    }
    if (!images.some(isPhoto)) {
        return null;
    }
    const all = counted(images.length, images.every(isPhoto) ? "photo" : "picture");
    const most = decoded(maxBody - REST_OF_CALL);
    // A whole number, but for a Mac that takes next to nothing.
    const about = most >= 1_000_000 ? String(Math.floor(most / 1_000_000)) : megabytes(most);
    return `${all}, ${megabytes(decoded(sum(images.map(taken))))} of about ${about} MB`;
}

/** Said of `count` photos picked for a session that was closed or deleted meanwhile. */
export function sessionGoneSaid(count: number): string {
    return count === 1
        ? "A photo was not added: its session is no longer there."
        : `${count} photos were not added: their session is no longer there.`;
}

function notAdded(count: number): string {
    return `${counted(count, "photo")} ${count === 1 ? "was" : "were"} not added`;
}

/**
 * Said of photos that could not be opened, each in the format given, where that is known. It names no
 * browser, as it is said in the phone app too.
 */
export function unopenedSaid(formats: (OtherFormat | null)[]): string {
    const known = [...new Set(formats)];
    const what = known.includes(null)
        ? formats.length === 1
            ? "it"
            : "they"
        : `${known.join(" and ")} photos`;
    return `${notAdded(formats.length)}: ${what} cannot be opened here.`;
}

/** Said of `count` photos whose files took too long to be read, which the browser may well open. */
export function lateSaid(count: number): string {
    return count === 1
        ? `${notAdded(count)}: it could not be read in time. If it is kept online, download it to the phone first.`
        : `${notAdded(count)}: they could not be read in time. If they are kept online, download them to the phone first.`;
}

/** Said of the `count` photos that were still to be added as `error` ended the work on them. */
export function brokenSaid(count: number, error: unknown): string {
    const what =
        count > 0
            ? `${notAdded(count)}, as something went wrong`
            : "The photos could not be made smaller";
    return `${what}: ${String(error)}`;
}

/** Said of `count` photos that would not fit even at the last step. */
export function noRoomSaid(count: number): string {
    return count === 1
        ? `${notAdded(count)}: this message has no room for it. Made any smaller, it could not be read. Send the message, then add the photo to the next one.`
        : `${notAdded(count)}: this message has no room for them. Made any smaller, they could not be read. Send it, then add them to the next one.`;
}
