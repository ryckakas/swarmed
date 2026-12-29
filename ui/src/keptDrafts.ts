import type { NamedPress } from "./api/client";
import type { Tracker } from "./api/types";
import type { IssueLink } from "./issues";
import type { ReviewComment } from "./review";
import type { PullLink } from "./reviewing";

// What was typed and not sent, in the form the phone app keeps it in for the next page, as Android
// ends the app in the background whenever it likes (`keepDrafts.ts` hands it over and takes it back).
// Pure, so that it can be tested.
//
// - Each text has a place, `<format>/<kind>/<id>`: `1/message/12`, `1/new-task/<repository>`. The
//   app compares places and reads neither them nor the texts, which are JSON of the page's own.
// - The page that reads a text can be another version than the one that wrote it, newer or older, as
//   the host's Swarmed is updated and can go back. So format 1 is only ever added to: a field may
//   come, and none is renamed, dropped or given another meaning. What cannot be done that way gets a
//   format of its own, which an older page then leaves alone.
// - What a page does not know it leaves alone, and never writes over or deletes by itself: a name of
//   another format or kind, and a text it cannot read. A field it knows that is not as it should be
//   makes the whole text such a one: a mark passed over would have a message sent a second time.
// - A field that is not known is lost only as the user changes what stands at that place.
// - Pictures are never kept, only how many there were. A line of a file that git ignores may be a
//   secret, so a comment on one is kept without it, and comes back in the list of comments alone.

/** The format this page writes, and the only one it reads. */
const FORMAT = "1";

/** The most the app takes, in UTF-16 units (`crates/protocol/recorded/README.md`). */
export const LIMITS = { place: 1024, text: 262_144, places: 200, all: 1_048_576 };

/**
 * How old a press may be for the host to be asked what came of it. A host forgets a press after 24
 * hours, and says then that it was not done, which would have a message sent a second time.
 */
export const ASKED_WITHIN = 20 * 60 * 60 * 1000;

/** The places whose text is kept, of all that hold something unsent (`UnsentPlace`). */
export type KeptPlace =
    | { kind: "message"; sessionId: number }
    | { kind: "new-session"; taskId: number }
    | { kind: "comments"; taskId: number }
    | { kind: "new-task"; project: string };

/** The press a text went out by, and when, by the clock. */
export interface Mark extends NamedPress {
    at: number;
}

/** What stands in a box: its words with pastes and quotes in full, and the host's files with it. */
export interface KeptWords {
    text: string;
    files: string[];
    /** How many pictures were there, which are not kept. */
    photos: number;
}

/** A message that was handed over, and may have arrived. */
export interface KeptSent {
    text: string;
    files: string[];
    /** What the host is asked by what came of it; `null` where it cannot be. */
    press: Mark | null;
    /** `Sending` in `lostMessages.ts` says what these two are. */
    before: number | null;
    shown: boolean;
    /** Whether it is back in the box, and so part of the text there. */
    inBox: boolean;
}

/** A session's message box. */
export interface KeptMessage extends KeptWords {
    sent: KeptSent[];
    /** The waiting messages that are in the box, and have not left the queue yet (`takeBack.ts`). */
    leaving: { id: number; text: string }[];
}

/** A start from New that was asked for, and may be there. */
export interface KeptStart {
    press: Mark;
    /** The task it was asked for as; `null` for a session in a task. */
    name: string | null;
    /** What was there before it, by id. */
    before: number[];
    /** The words it was asked for with, which the box may no longer hold as they were. */
    words: Omit<KeptWords, "photos">;
}

/** New's words for a repository, or for a session in a task. */
export interface KeptNew extends KeptWords {
    issue: IssueLink | null;
    pull: PullLink | null;
    start: KeptStart | null;
}

/** The comments on the lines of a task. */
export interface KeptComments {
    comments: ReviewComment[];
    /** Those handed over, which may have arrived: none of them is in `comments`. */
    sent: { press: Mark; comments: ReviewComment[] }[];
}

/** The name of `place` for the app. */
export function placeName(place: KeptPlace): string {
    return `${FORMAT}/${place.kind}/${idOf(place)}`;
}

function idOf(place: KeptPlace): string | number {
    switch (place.kind) {
        case "message":
            return place.sessionId;
        case "new-task":
            return place.project;
        case "new-session":
        case "comments":
            return place.taskId;
    }
}

/** The place `name` stands for; `null` for one of another format, or of a kind nobody knows here. */
export function placeNamed(name: string): KeptPlace | null {
    const [, format, kind, id = ""] = /^([^/]*)\/([^/]*)\/([\s\S]+)$/.exec(name) ?? [];
    if (format !== FORMAT) {
        return null;
    }
    if (kind === "new-task") {
        return { kind, project: id };
    }
    const number = /^[1-9]\d*$/.test(id) ? Number(id) : null;
    if (number === null || !Number.isSafeInteger(number)) {
        return null;
    }
    if (kind === "message") {
        return { kind, sessionId: number };
    }
    return kind === "new-session" || kind === "comments" ? { kind, taskId: number } : null;
}

/** Whether the app has room for `text` at the place `name`, beside all else that it keeps. */
export function hasRoom(kept: ReadonlyMap<string, string>, name: string, text: string): boolean {
    const others = Array.from(kept).filter(([other]) => other !== name);
    const all = others.reduce((sum, [, { length }]) => sum + length, text.length);
    return (
        name.length <= LIMITS.place &&
        text.length <= LIMITS.text &&
        others.length < LIMITS.places &&
        all <= LIMITS.all
    );
}

/** Whether the host can still say at `now` what came of `press`: a clock that was set back cannot tell. */
export function canAskAfter(press: Mark | null, now: number): press is Mark {
    return press !== null && press.at <= now && now - press.at <= ASKED_WITHIN;
}

/** Whether a box with these words is kept at all: not for its pictures alone, which are not. */
export function holdsWords({ text, files }: Pick<KeptWords, "text" | "files">): boolean {
    return text.trim() !== "" || files.length > 0;
}

type Fields = Record<string, unknown>;

/**
 * `fields` as JSON, without those that say nothing: `null`, `undefined` and lists with no entries.
 * `false` and 0 stay, so whoever need not say a flag or a count gives `null` for it.
 */
function written(fields: Fields): string {
    return JSON.stringify(filled(fields));
}

function filled(fields: Fields): Fields {
    const says = (value: unknown) =>
        value !== null && value !== undefined && !(Array.isArray(value) && value.length === 0);
    return Object.fromEntries(Object.entries(fields).filter(([, value]) => says(value)));
}

function wordsFields({ text, files, photos }: KeptWords): Fields {
    return { text, files, photos: photos === 0 ? null : photos };
}

/** `sent` as it is kept: its words are left out where they are all of the `box`, as mostly. */
function sentFields({ text, files, press, before, shown, inBox }: KeptSent, box: string): Fields {
    const own = inBox && text === box ? null : text;
    return filled({ text: own, files, press, before, shown, inBox: inBox ? true : null });
}

/** `message` as the app keeps it; `null` where there is nothing to keep. */
export function messageText(message: KeptMessage): string | null {
    const { text, sent, leaving } = message;
    if (!(holdsWords(message) || sent.length > 0 || leaving.length > 0)) {
        return null;
    }
    const each = sent.map((one) => sentFields(one, text));
    return written({ ...wordsFields(message), sent: each, leaving });
}

function startFields({ press, name, before, words }: KeptStart, box: KeptWords): Fields {
    const same = words.text === box.text;
    return filled({ press, name, before, text: same ? null : words.text, files: words.files });
}

/** New's words as the app keeps them; `null` where there are none. */
export function newText(words: KeptNew): string | null {
    if (!holdsWords(words)) {
        return null;
    }
    const { issue, pull, start } = words;
    const asked = start === null ? null : startFields(start, words);
    return written({ ...wordsFields(words), issue, pull, start: asked });
}

function commentFields(comment: ReviewComment): Fields {
    const { path, line, side, code, text, unquoted, maybeSent } = comment;
    return filled({
        path,
        line,
        side,
        code: unquoted ? null : code,
        text,
        unquoted: unquoted ? true : null,
        maybeSent: maybeSent ? true : null,
    });
}

/** The comments of a task as the app keeps them; `null` where there are none. */
export function commentsText({ comments, sent }: KeptComments): string | null {
    if (comments.length === 0 && sent.length === 0) {
        return null;
    }
    return written({
        comments: comments.map(commentFields),
        sent: sent.map((one) => ({ press: one.press, comments: one.comments.map(commentFields) })),
    });
}

/** Thrown at what is not as it should be. It says nothing of it, which is what somebody typed. */
class Unreadable extends Error {}

type Read<T> = (value: unknown) => T;

/** Reads what `is` one of its kind. */
function only<T>(is: (value: unknown) => value is T): Read<T> {
    return (value) => {
        if (is(value)) {
            return value;
        }
        throw new Unreadable();
    };
}

const words = only((value): value is string => typeof value === "string");
const flag = only((value): value is boolean => typeof value === "boolean");
/** An id, a line, a count or a time. */
const count = only((value): value is number => Number.isSafeInteger(value) && Number(value) >= 0);
const fields = only(
    (value): value is Fields =>
        typeof value === "object" && value !== null && !Array.isArray(value),
);
const side = only((value): value is ReviewComment["side"] => value === "new" || value === "old");
const tracker = only((value): value is Tracker => value === "linear" || value === "jira");

function listOf<T>(read: Read<T>): Read<T[]> {
    const list = only((value): value is unknown[] => Array.isArray(value));
    return (value) => list(value).map(read);
}

/** What `read` reads of `value`, or `otherwise` where that was left out, or is nothing. */
function given<T>(value: unknown, read: Read<T>, otherwise: T): T {
    return value === undefined || value === null ? otherwise : read(value);
}

function wordsIn({ text, files, photos }: Fields): KeptWords {
    return {
        text: words(text),
        files: given(files, listOf(words), []),
        photos: given(photos, count, 0),
    };
}

const mark: Read<Mark> = (value) => {
    const { command, key, run, at } = fields(value);
    return { command: words(command), key: words(key), run: words(run), at: count(at) };
};

const sentIn =
    (box: string): Read<KeptSent> =>
    (value) => {
        const { text, files, press, before, shown, inBox } = fields(value);
        const isBack = given(inBox, flag, false);
        return {
            text: isBack ? given(text, words, box) : words(text),
            files: given(files, listOf(words), []),
            press: given(press, mark, null),
            before: given<number | null>(before, count, null),
            shown: flag(shown),
            inBox: isBack,
        };
    };

const leavingIn: Read<{ id: number; text: string }> = (value) => {
    const { id, text } = fields(value);
    return { id: count(id), text: words(text) };
};

const messageIn: Read<KeptMessage> = (value) => {
    const said = fields(value);
    const box = wordsIn(said);
    return {
        ...box,
        sent: given(said.sent, listOf(sentIn(box.text)), []),
        leaving: given(said.leaving, listOf(leavingIn), []),
    };
};

const issueIn: Read<IssueLink> = (value) => {
    const { number, tracker_issue, title, prompt } = fields(value);
    const trackers = given<IssueLink["tracker_issue"]>(
        tracker_issue,
        (its) => ({ tracker: tracker(fields(its).tracker), key: words(fields(its).key) }),
        null,
    );
    return {
        number: count(number),
        tracker_issue: trackers,
        title: words(title),
        prompt: words(prompt),
    };
};

const pullIn: Read<PullLink> = (value) => {
    const { number, title, head, fork, prompt } = fields(value);
    return {
        number: count(number),
        title: words(title),
        head: words(head),
        fork: flag(fork),
        prompt: words(prompt),
    };
};

const startIn =
    (box: string): Read<KeptStart> =>
    (value) => {
        const { press, name, before, text, files } = fields(value);
        return {
            press: mark(press),
            name: given<string | null>(name, words, null),
            before: given(before, listOf(count), []),
            words: { text: given(text, words, box), files: given(files, listOf(words), []) },
        };
    };

const newIn: Read<KeptNew> = (value) => {
    const said = fields(value);
    const box = wordsIn(said);
    return {
        ...box,
        issue: given<IssueLink | null>(said.issue, issueIn, null),
        pull: given<PullLink | null>(said.pull, pullIn, null),
        start: given<KeptStart | null>(said.start, startIn(box.text), null),
    };
};

const commentIn: Read<ReviewComment> = (value) => {
    const said = fields(value);
    const unquoted = given(said.unquoted, flag, false);
    return {
        path: words(said.path),
        line: count(said.line),
        side: side(said.side),
        code: unquoted ? "" : words(said.code),
        text: words(said.text),
        ...(unquoted ? { unquoted } : {}),
        ...(given(said.maybeSent, flag, false) ? { maybeSent: true } : {}),
    };
};

const commentsIn: Read<KeptComments> = (value) => {
    const { comments, sent } = fields(value);
    const sentTogether: Read<KeptComments["sent"][number]> = (one) => ({
        press: mark(fields(one).press),
        comments: listOf(commentIn)(fields(one).comments),
    });
    return {
        comments: given(comments, listOf(commentIn), []),
        sent: given(sent, listOf(sentTogether), []),
    };
};

/** Reads a text by `read`; `null` where it is not as this page would have written it. */
function reading<T>(read: Read<T>): (text: string) => T | null {
    return (text) => {
        try {
            return read(JSON.parse(text));
        } catch {
            // Neither thrown on nor told: what cannot be read is still what somebody typed.
            return null;
        }
    };
}

/** What `messageText` wrote, `null` where that cannot be read; the same for the two after it. */
export const readMessage = reading(messageIn);
export const readNew = reading(newIn);
export const readComments = reading(commentsIn);
