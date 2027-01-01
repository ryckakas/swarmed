import type { AppClock, AppDraft, AppHost, AppLook, HostColour, LinkCause } from "./client";

// What the page and the phone app around it say to each other, as JSON text, each with a `type`:
// what the page says is written here, and what the app says is read. When each is said, and why, is
// `bridge.ts`'s. The rules both sides keep to are in `crates/protocol/recorded/README.md`, and each
// message is recorded beside it, where the app's own tests read the same files.
//
// - The app is updated apart from the host, whose files this page is one of, so either can be the
//   newer one. What is not known here is passed over: a type, a field, a colour.
// - One exception: what belongs to an ask and cannot be read is `Unread`. Passed over, it would leave
//   that ask waiting for good. It is no `failed`, with which the app says that it is done with the
//   ask: here it knows of nothing, and goes on.

/**
 * The protocol numbers this page speaks, the newest first: those of the host whose UI it is
 * (`SPOKEN` in `crates/protocol/src/numbers.rs`).
 */
export const SPOKEN: readonly number[] = [1];

/**
 * The most a piece of a body holds, in UTF-16 units. The app reads no message longer than 1,048,576
 * of them. Written into one, a piece is at most twice as long, as a body is JSON and has no bare
 * control characters.
 */
export const PIECE = 256 * 1024;

/**
 * The most pieces of one answer that are under way, taken by no reader yet. It is the app that
 * keeps to it: the page only says what was taken.
 */
export const UNDER_WAY = 8;

/** A piece of a body, of an ask's or of an answer's. */
interface Piece {
    type: "piece";
    id: number;
    text: string;
    last: boolean;
}

/** What the page says to the app. */
export type PageSays =
    | { type: "hello"; speaks: readonly number[] }
    /** Asks the host for `path`; the body follows in as many `pieces`, none without one. */
    | {
          type: "ask";
          id: number;
          method: string;
          path: string;
          headers: Record<string, string>;
          pieces: number;
      }
    | Piece
    /** Its reader took so many pieces of the answer, and as many more may come. */
    | { type: "took"; id: number; pieces: number }
    | { type: "stop"; id: number }
    /** How many layers lie open, each of which a Back closes. */
    | { type: "layers"; open: number }
    /** What a newer app would add, a line each. */
    | { type: "newer"; text: string }
    /** The user's look, for the app to keep; without a `background` where that is no plain colour. */
    | { type: "look"; text: string; background?: string }
    /** The page took over the drafts the app had, and says each change of them from now on. */
    | { type: "drafts" }
    /** All that is at `place` of what was typed and not sent; without a `text`, nothing any more. */
    | { type: "draft"; place: string; text?: string }
    /** The user wants the app's own screen, which it shows over the page. */
    | { type: "own-screen" }
    /** The page is about to open a field for photos, once the app says `choose`. */
    | { type: "choosing" }
    /** The user pressed Try again. No ask says so: the page makes the same ones by itself. */
    | { type: "try" }
    /** These sessions wait for the user, and no other does. */
    | { type: "waiting"; sessions: readonly number[] }
    /** The page knows what to do with what another app shared. */
    | { type: "shares" }
    /** The user chose where this share goes, `share-content` answers. */
    | { type: "share-take"; share: number }
    /** All of it is there, or the user does not want it: the app deletes it. */
    | { type: "share-placed" | "share-dropped"; share: number }
    /** Neither of the two: the app keeps it. */
    | { type: "share-later"; share: number };

/** What the app says to the page. */
export type AppSays =
    | {
          type: "hello";
          /** The protocol number to go by; `null` where the app speaks none of the page's. */
          picked: number | null;
          version: string;
          /** The fingerprint of the UI's files this page was loaded from. */
          ui: string | null;
          offers: string[];
          host: AppHost | null;
          /** The hours of the phone's times; `null` where the app says none, or others than these. */
          clock: AppClock | null;
          /** What the app kept of the user's look; `null` for none. */
          look: AppLook | null;
          /** What the app kept of what was typed and not sent. */
          drafts: AppDraft[];
      }
    /** The head of an answer, whose body follows in pieces. */
    | { type: "answer"; id: number; status: number; headers: Record<string, string> }
    | Piece
    /** No answer comes, or no more of it. */
    | { type: "failed"; id: number }
    | { type: "standing"; up: true }
    /** With no `cause` the app has nothing to name: the link is only being made. */
    | { type: "standing"; up: false; cause: LinkCause | null }
    | { type: "back" }
    /** Answers a `choosing`: the app has the user choose for the field that carries `word`. */
    | { type: "choose"; word: string }
    /** The document of the frame that was to load `view`, an id of the host's, did not come. */
    | { type: "view-failed"; view: string }
    /** The user pressed the notice of this session, and wants to see it. */
    | { type: "open"; session: number }
    /** A newer UI of the host's is there, which the page gets once it is loaded again. */
    | { type: "ui"; fingerprint: string }
    | ShareSaid;

/** What the app says of something that another app shared, by its number. */
export type ShareSaid =
    /** It waits for a place. With `again` it may be somewhere already. */
    | { type: "share"; share: number; text: boolean; images: number; again: boolean }
    /** What is in it; each of the `images` is an address of the page's own, good once. */
    | { type: "share-content"; share: number; text: string | null; images: string[] }
    /** It is no more, or not for this page. */
    | { type: "share-gone"; share: number };

/** Something the app said of ask `id` that the page cannot read. */
export interface Unread {
    type: "unread";
    id: number;
}

/** `says` as it goes to the app. */
export function written(says: PageSays): string {
    return JSON.stringify(says);
}

/** `text` in pieces of at most `most` UTF-16 units, 2 or more, none of which ends inside a character. */
export function cut(text: string, most = PIECE): string[] {
    const pieces: string[] = [];
    let from = 0;
    while (from < text.length) {
        const to = betweenCharacters(text, from + most);
        pieces.push(text.slice(from, to));
        from = to;
    }
    return pieces;
}

/** `at`, or the place before it where `at` is between the two halves of a character. */
function betweenCharacters(text: string, at: number): number {
    const before = text.charCodeAt(at - 1);
    const after = text.charCodeAt(at);
    const halves = before >= 0xd800 && before < 0xdc00 && after >= 0xdc00 && after < 0xe000;
    return halves ? at - 1 : at;
}

type Fields = Record<string, unknown>;

/** What the app says of one ask, by its type; `null` where the rest of it is broken. */
const OF_AN_ASK: ReadonlyMap<unknown, (id: number, said: Fields) => AppSays | null> = new Map([
    ["answer", readAnswer],
    ["piece", readPiece],
    ["failed", (id): AppSays => ({ type: "failed", id })],
]);

/** What else the app says, by its type; `null` for what is passed over. */
const OF_THE_PAGE: ReadonlyMap<unknown, (said: Fields) => AppSays | null> = new Map([
    ["hello", readHello],
    ["standing", readStanding],
    ["back", (): AppSays => ({ type: "back" })],
    ["choose", readChoose],
    ["view-failed", readViewFailed],
    ["open", readOpen],
    ["ui", readUi],
    ["share", readShare],
    ["share-content", readContent],
    ["share-gone", ({ share }): AppSays | null => (isId(share) ? gone(share) : null)],
]);

/** What the app says with `text`, a message's data; `null` for what is to be passed over. */
export function readApp(text: unknown): AppSays | Unread | null {
    const said = fieldsOf(parsed(text));
    const ofAnAsk = OF_AN_ASK.get(said.type);
    if (ofAnAsk === undefined) {
        return OF_THE_PAGE.get(said.type)?.(said) ?? null;
    }
    const { id } = said;
    return isId(id) ? (ofAnAsk(id, said) ?? { type: "unread", id }) : null;
}

function readAnswer(id: number, { status, headers }: Fields): AppSays | null {
    const read = headersOf(headers);
    return Number.isInteger(status) && read !== null
        ? { type: "answer", id, status: Number(status), headers: read }
        : null;
}

function readPiece(id: number, { text, last }: Fields): AppSays | null {
    return typeof text === "string" && typeof last === "boolean"
        ? { type: "piece", id, text, last }
        : null;
}

/** Whatever else is broken in it, the app has answered: without that the page would wait for good. */
function readHello(said: Fields): AppSays {
    const { picked, version, ui, offers, host, clock, look, drafts } = said;
    return {
        type: "hello",
        picked: typeof picked === "number" ? picked : null,
        version: typeof version === "string" ? version : "",
        ui: typeof ui === "string" ? ui : null,
        offers: Array.isArray(offers) ? offers.filter((offer) => typeof offer === "string") : [],
        host: readHost(fieldsOf(host)),
        clock: CLOCKS.find((one) => one === clock) ?? null,
        look: readLook(fieldsOf(look)),
        drafts: Array.isArray(drafts) ? drafts.flatMap(readDraft) : [],
    };
}

/** One draft of a list, or none where it is broken. */
function readDraft(draft: unknown): AppDraft[] {
    const { place, text } = fieldsOf(draft);
    return typeof place === "string" && typeof text === "string" ? [{ place, text }] : [];
}

const CLOCKS: readonly AppClock[] = [12, 24];

const COLOURS: readonly HostColour[] = ["blue", "green", "violet", "berry", "grey"];

/** With a colour that only a newer app has, the host is grey, as in the app itself. */
function readHost({ name, colour }: Fields): AppHost | null {
    const known = COLOURS.find((one) => one === colour) ?? "grey";
    return typeof name === "string" ? { name, colour: known } : null;
}

function readLook({ text, background }: Fields): AppLook | null {
    const colour = typeof background === "string" ? background : null;
    return typeof text === "string" ? { text, background: colour } : null;
}

const CAUSES: readonly LinkCause[] = ["offline", "no-relay", "app-too-old", "stopped", "silent"];

function readStanding({ up, cause }: Fields): AppSays | null {
    if (typeof up !== "boolean") {
        return null;
    }
    return up ? { type: "standing", up } : { type: "standing", up, cause: readCause(cause) };
}

/**
 * A cause that only a newer app names is one this page has no words for. The app has found out
 * something, so it is not taken for a link that is only being made: the host does not answer.
 */
function readCause(cause: unknown): LinkCause | null {
    return cause === undefined || cause === null
        ? null
        : (CAUSES.find((one) => one === cause) ?? "silent");
}

function readUi({ fingerprint }: Fields): AppSays | null {
    return typeof fingerprint === "string" ? { type: "ui", fingerprint } : null;
}

/** The word becomes a part of the field's `accept`, where any other sign could begin a new entry. */
function readChoose({ word }: Fields): AppSays | null {
    return typeof word === "string" && /^[a-z0-9]+$/.test(word) ? { type: "choose", word } : null;
}

function readViewFailed({ view }: Fields): AppSays | null {
    return typeof view === "string" ? { type: "view-failed", view } : null;
}

function readOpen({ session }: Fields): AppSays | null {
    return isId(session) ? { type: "open", session } : null;
}

function readShare({ share, text, images, again }: Fields): AppSays | null {
    const isWhole = typeof text === "boolean" && typeof again === "boolean";
    return isId(share) && isWhole && Number.isSafeInteger(images) && Number(images) >= 0
        ? { type: "share", share, text, images: Number(images), again }
        : null;
}

/**
 * One whose rest is broken counts as gone, as the page waits for it. An image is loaded from the
 * address as it is given here, so it is none but the app's own door for that.
 */
function readContent({ share, text = null, images }: Fields): AppSays | null {
    if (!isId(share)) {
        return null;
    }
    const isText = text === null || typeof text === "string";
    return isText && Array.isArray(images) && images.every(isSharedImage)
        ? { type: "share-content", share, text, images }
        : gone(share);
}

function gone(share: number): AppSays {
    return { type: "share-gone", share };
}

function isSharedImage(address: unknown): address is string {
    return typeof address === "string" && /^\/share\/[a-z0-9]+$/.test(address);
}

/** The page counts its asks from 1, the host its sessions, and the app what was shared. */
function isId(id: unknown): id is number {
    return Number.isSafeInteger(id) && Number(id) > 0;
}

/** An answer's headers, if each is text. */
function headersOf(headers: unknown): Record<string, string> | null {
    if (typeof headers !== "object" || headers === null || Array.isArray(headers)) {
        return null;
    }
    const all = Object.entries(headers);
    return all.every(([, value]) => typeof value === "string") ? Object.fromEntries(all) : null;
}

function parsed(text: unknown): unknown {
    try {
        return typeof text === "string" ? JSON.parse(text) : null;
    } catch {
        return null;
    }
}

/** The fields of `value`; none for what is no object. */
function fieldsOf(value: unknown): Fields {
    return typeof value === "object" && value !== null ? (value as Fields) : {};
}
