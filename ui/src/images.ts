// Images pasted into a message box. Until the message goes, one is kept in the draft, in the
// window's memory, as the rest of a draft is. When it goes, the core keeps it as a file of the
// session's own (`attachments/<session>/` in the data directory) and it is attached by its
// path like any file. Pure, so it can be tested; the core checks everything again.

import type { Base, Shape, Size } from "./drawing";

/** The formats agents read, the only ones that can be pasted. */
export type ImageFormat = "png" | "jpeg" | "gif" | "webp";

/** The largest image that can be pasted, in megabytes, as the core keeps them. */
export const MAX_IMAGE_MB = 20;

const MAX_IMAGE_BYTES = MAX_IMAGE_MB * 1024 * 1024;

/** Why an image too large is refused, as the core says it. */
const TOO_LARGE = `an image of more than ${MAX_IMAGE_MB} MB cannot be attached`;

/** An image pasted into a message still being written. */
export interface PastedImage {
    /** Tells it apart from the others in the same draft. */
    key: number;
    format: ImageFormat;
    /** The image itself, in base64, as the core is handed it. */
    data: string;
    /**
     * For one drawn on in the message box (`drawing.ts`): the image it was drawn on and what was
     * drawn, so that Draw on it opens them again. In memory only, as the rest of the draft is.
     */
    drawn?: { base: Base; shapes: Shape[] };
    /**
     * For a photo added from the gallery or the camera (`phone/photos.ts`), which is made smaller
     * again when more come. One drawn on since is an image like any other, and is left as it is.
     */
    photo?: Photo;
}

/** What is known of a photo made smaller for a message. */
export interface Photo {
    /** Tells it apart from every other photo of the page, from before it was made. */
    id: number;
    /** How far it was made smaller: a place in `STEPS` (`phone/photos.ts`). */
    step: number;
    /** How large it is by now, in pixels. */
    size: Size;
}

/**
 * A photo being made smaller (`phone/makePhotos.ts`). It holds a place in its message box from the
 * start: a new one behind the draft's images, one that is made smaller again where it stands.
 */
export type PhotoInMaking = Pick<Photo, "id">;

/** What a pasted image turned out to be: one to keep, or why it cannot be. */
export type Checked = { format: ImageFormat } | { refused: string };

function startsWith(bytes: Uint8Array, start: number[], at = 0): boolean {
    return start.every((byte, index) => bytes[at + index] === byte);
}

function ascii(text: string): number[] {
    return [...text].map((char) => char.charCodeAt(0));
}

/** The format agents read that `bytes` are in, told by their first bytes, or `null`. */
function formatOf(bytes: Uint8Array): ImageFormat | null {
    if (startsWith(bytes, [0x89, ...ascii("PNG\r\n\x1a\n")])) {
        return "png";
    }
    if (startsWith(bytes, [0xff, 0xd8, 0xff])) {
        return "jpeg";
    }
    if (startsWith(bytes, ascii("GIF87a")) || startsWith(bytes, ascii("GIF89a"))) {
        return "gif";
    }
    if (startsWith(bytes, ascii("RIFF")) && startsWith(bytes, ascii("WEBP"), 8)) {
        return "webp";
    }
    return null;
}

const HEIF_BRANDS = ["heic", "heix", "hevc", "heim", "mif1", "msf1"];

/** The formats known by name that agents do not read. */
export type OtherFormat = "TIFF" | "BMP" | "AVIF" | "HEIC";

/** Which of those `bytes` are in, told by their first bytes, or `null` for anything else. */
export function otherFormatOf(bytes: Uint8Array): OtherFormat | null {
    const brand = String.fromCharCode(...bytes.slice(8, 12));
    const boxed = startsWith(bytes, ascii("ftyp"), 4);
    if (startsWith(bytes, ascii("II*\0")) || startsWith(bytes, ascii("MM\0*"))) {
        return "TIFF";
    }
    if (startsWith(bytes, ascii("BM"))) {
        return "BMP";
    }
    if (boxed && brand === "avif") {
        return "AVIF";
    }
    return boxed && HEIF_BRANDS.includes(brand) ? "HEIC" : null;
}

/** What an image agents do not read is, as the core says it. */
function named(bytes: Uint8Array): string {
    const format = otherFormatOf(bytes);
    if (format === null) {
        return "what was pasted";
    }
    return format === "AVIF" ? "an AVIF image" : `a ${format} image`;
}

/**
 * Whether `bytes` can be pasted: a format agents read, told by its first bytes and not by a
 * name, and not too large. Anything else is refused with the reason, in the core's words.
 */
export function checkImage(bytes: Uint8Array): Checked {
    if (bytes.length > MAX_IMAGE_BYTES) {
        return { refused: TOO_LARGE };
    }
    const format = formatOf(bytes);
    if (format === null) {
        const what = named(bytes);
        return {
            refused: `${what} cannot be attached: agents read only PNG, JPEG, GIF and WebP images`,
        };
    }
    return { format };
}

/** What a paste holds that might be an image: what its type says, not what it is. */
export function imagesAmong<T extends { type: string }>(files: Iterable<T>): T[] {
    return [...files].filter((file) => file.type.startsWith("image/"));
}

/**
 * Whether a paste is text copied from a document, with a picture of that text beside it: it
 * holds plain text and rich text (`text/rtf`), which spreadsheets and word processors put
 * beside a picture of what was selected. Such a paste is the text alone. An image copied in a
 * browser may come with its address as text, and never with rich text, so it stays an image.
 */
export function isTextWithItsPicture(types: readonly string[], text: string): boolean {
    return text !== "" && types.includes("text/rtf");
}

/** `bytes` in base64, a piece at a time: one call with all of them would overflow the stack. */
export function toBase64(bytes: Uint8Array): string {
    const pieces: string[] = [];
    for (let at = 0; at < bytes.length; at += 0x8000) {
        pieces.push(String.fromCharCode(...bytes.subarray(at, at + 0x8000)));
    }
    return btoa(pieces.join(""));
}

/** Where the window can show a pasted image from: its own data, as its policy allows. */
export function imageSource(image: Pick<PastedImage, "format" | "data">): string {
    return `data:image/${image.format};base64,${image.data}`;
}

/** The images of a draft with those `added`, each with a key no other has. */
export function withImages(
    images: PastedImage[],
    added: Omit<PastedImage, "key">[],
): PastedImage[] {
    let key = Math.max(0, ...images.map((image) => image.key));
    return [...images, ...added.map((image) => ({ ...image, key: ++key }))];
}

/** The folder session `session`'s pasted images are kept in, once the root is known. */
export function imageFolder(root: string | null, session: number): string | null {
    return root === null ? null : `${root.replace(/\/+$/, "")}/${session}`;
}

/**
 * Whether `file`, attached to a message, is an image pasted into the session whose folder is
 * `folder`: a file right in it, under a name the core gives. Anything else is a file like any.
 */
export function isPastedImage(file: string, folder: string | null): boolean {
    if (folder === null || !file.startsWith(`${folder}/`)) {
        return false;
    }
    return /^pasted-\d+\.(png|jpg|gif|webp)$/.test(file.slice(folder.length + 1));
}

/** What a paste's images turned out to be: those to add to the draft, and why others were not. */
export interface ReadPaste {
    images: Omit<PastedImage, "key">[];
    refused: string[];
}

/** Reads one pasted image and checks it; one too large is refused before it is read. */
async function readOne(file: Blob): Promise<Checked & { bytes?: Uint8Array }> {
    if (file.size > MAX_IMAGE_BYTES) {
        return { refused: TOO_LARGE };
    }
    const bytes = new Uint8Array(await file.arrayBuffer());
    return { ...checkImage(bytes), bytes };
}

/** Reads the images of a paste and checks each. The core checks them again when it keeps them. */
export async function readPasted(files: Blob[]): Promise<ReadPaste> {
    const read: ReadPaste = { images: [], refused: [] };
    for (const one of await Promise.all(files.map(readOne))) {
        if ("refused" in one) {
            read.refused.push(one.refused);
        } else if (one.bytes) {
            read.images.push({ format: one.format, data: toBase64(one.bytes) });
        }
    }
    return read;
}
