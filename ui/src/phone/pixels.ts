// Drawing a photo anew: smaller, the right way up, and with nothing but its pixels, so that where it
// was taken and by what does not go along. The only part of adding photos that needs a browser: the
// rest is handed it (`MakeSmaller`), so that tests stand in for it.
//
// A photo can be 50 megapixels, some 200 MB once opened, on a phone that ends a page for less. So one
// is opened at a time, and everything is let go of at once, rather than whenever the browser comes to
// tidy up. It is read through an `<img>`, which says how large it is before it is opened: that
// `createImageBitmap` has to be told, to open one smaller. The page's policy lets an `<img>` load
// `data:` addresses alone, never `blob:` ones.
//
// The canvas is not kept in memory (`willReadFrequently`), though it is read from: only for a canvas on
// the graphics card does Chrome open a photo at a smaller scale. On an Android emulator, drawing one of
// 50 megapixels had the page grow by some 320 MB rather than 380 at the first step, and by 220 rather
// than 410 at the third. What the card itself holds is not in these: an emulator draws without one. A
// card can be lost while the phone's camera is in front: then nothing is drawn, which `hasPixels` sees.

import type { Size } from "../drawing";
import { type OtherFormat, otherFormatOf, toBase64 } from "../images";
import { type Drawn, type Step, sizeAt } from "./photos";

/**
 * What came of a photo: it drawn anew, or the format the browser could not open, where known, or that
 * its file was not read in time.
 */
export type Made = Drawn | { unopened: OtherFormat | null } | { late: true };

/**
 * How long a file may take to be read. One that is kept online is fetched first, which can take
 * minutes or never end, while the photos of every other message wait for it.
 */
const READ_LIMIT = 2 * 60_000;

class ReadLate extends Error {}

/**
 * Draws `photo`, a file or the `data:` address of one drawn before, anew at `step`. Never rejects.
 * Given up at once with `signal`, whatever it then says.
 */
export type MakeSmaller = (photo: Blob | string, step: Step, signal: AbortSignal) => Promise<Made>;

/** See {@link MakeSmaller}. */
export const makeSmaller: MakeSmaller = async (photo, step, signal) => {
    const image = document.createElement("img");
    const canvas = document.createElement("canvas");
    try {
        await loaded(image, await addressOf(photo, signal), signal);
        const size = sizeAt({ width: image.naturalWidth, height: image.naturalHeight }, step);
        draw(canvas, image, size);
        return { data: toBase64(await encoded(canvas, step.quality)), size };
    } catch (error) {
        // For whatever reason: it is never sent as it was picked instead.
        if (error instanceof ReadLate) {
            return { late: true };
        }
        // Of one given up nobody asks for the format, and its first bytes may never come either.
        const unknown = signal.aborted || typeof photo === "string";
        return { unopened: unknown ? null : await formatOf(photo) };
    } finally {
        image.removeAttribute("src");
        canvas.width = 0;
        canvas.height = 0;
    }
};

/** Settles as `start` says, or rejects with `signal`. */
function untilAborted<T>(
    signal: AbortSignal,
    start: (done: (value: T) => void, failed: (why: unknown) => void) => void,
): Promise<T> {
    return new Promise((done, failed) => {
        signal.throwIfAborted();
        signal.addEventListener("abort", () => failed(signal.reason), { once: true });
        start(done, failed);
    });
}

/** The `data:` address of `photo`, which a file is read whole for. */
function addressOf(photo: Blob | string, signal: AbortSignal): Promise<string> | string {
    if (typeof photo === "string") {
        return photo;
    }
    // An `<img>` tells the format by the bytes, but takes no address that says it is no image.
    const typed = photo.type.startsWith("image/")
        ? photo
        : photo.slice(0, photo.size, "image/jpeg");
    const reader = new FileReader();
    signal.addEventListener("abort", () => reader.abort(), { once: true });
    return untilAborted(signal, (done, failed) => {
        const limit = setTimeout(() => {
            failed(new ReadLate());
            reader.abort();
        }, READ_LIMIT);
        reader.addEventListener("loadend", () => clearTimeout(limit), { once: true });
        reader.addEventListener("load", () => done(String(reader.result)), { once: true });
        reader.addEventListener("error", () => failed(reader.error), { once: true });
        reader.readAsDataURL(typed);
    });
}

function loaded(image: HTMLImageElement, address: string, signal: AbortSignal): Promise<void> {
    return untilAborted(signal, (done, failed) => {
        image.addEventListener("load", () => done(), { once: true });
        image.addEventListener("error", failed, { once: true });
        image.src = address;
    });
}

/** Draws `image` over the whole of `canvas`, made as large as `size`, the way its EXIF turns it. */
function draw(canvas: HTMLCanvasElement, image: HTMLImageElement, size: Size) {
    canvas.width = size.width;
    canvas.height = size.height;
    const context = canvas.getContext("2d");
    if (context === null) {
        throw new Error("no canvas can be drawn on");
    }
    context.imageSmoothingQuality = "high";
    context.drawImage(image, 0, 0, size.width, size.height);
    if (!hasPixels(context, size)) {
        throw new Error("nothing was drawn");
    }
    // Under what can be seen through, which a JPEG would have black.
    context.globalCompositeOperation = "destination-over";
    context.fillStyle = "#fff";
    context.fillRect(0, 0, size.width, size.height);
}

/** How many rows are looked at in one go. */
const ROWS = 64;

/**
 * Whether anything was drawn. A browser that has no memory left to open a photo draws nothing and
 * does not say so, and an empty picture would go to the agent.
 */
function hasPixels(context: CanvasRenderingContext2D, { width, height }: Size): boolean {
    for (let top = 0; top < height; top += ROWS) {
        const { data } = context.getImageData(0, top, width, Math.min(ROWS, height - top));
        for (let alpha = 3; alpha < data.length; alpha += 4) {
            if (data[alpha] !== 0) {
                return true;
            }
        }
    }
    return false;
}

async function encoded(canvas: HTMLCanvasElement, quality: number): Promise<Uint8Array> {
    const blob = await new Promise<Blob | null>((done) =>
        canvas.toBlob(done, "image/jpeg", quality),
    );
    if (blob === null) {
        throw new Error("the photo could not be made into a file");
    }
    return new Uint8Array(await blob.arrayBuffer());
}

/** Which format `photo` is in, by its first bytes, if they can be read at all. */
async function formatOf(photo: Blob): Promise<OtherFormat | null> {
    const start = await photo
        .slice(0, 16)
        .arrayBuffer()
        .catch(() => null);
    return start === null ? null : otherFormatOf(new Uint8Array(start));
}
