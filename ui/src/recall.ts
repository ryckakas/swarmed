// Bringing back what was sent to a session with ↑ and ↓ in its message box, as a terminal does.
// Pure, so it can be tested.

import type { AgentEvent } from "./api/types";
import { typedAgain } from "./githubMentions";
import type { Draft } from "./sending";
import { isFromSession, splitFiles } from "./transcript";

/** What of a key press decides whether it brings back a message. */
export interface RecallPress {
    key: string;
    metaKey: boolean;
    ctrlKey: boolean;
    altKey: boolean;
    shiftKey: boolean;
}

/** Which way a key goes through the messages sent: back to older ones, or on to newer ones. */
export type Direction = "older" | "newer";

/**
 * Which way `press` goes through the messages sent, or `null` if it is not a key that does here.
 * ↑ only with the caret at the very start and ↓ only at the very end, with no selection and no
 * modifier: anywhere else they move the caret, so a message of several lines stays editable.
 * Not "on the first line": a long line the box wraps is several rows of one line, which the
 * text does not tell apart, and ↑ has to move between them. On the first row ↑ takes the caret
 * to the start and on the last ↓ takes it to the end, so one more press gets here.
 */
export function recallDirection(
    press: RecallPress,
    value: string,
    start: number,
    end: number,
): Direction | null {
    if (press.metaKey || press.ctrlKey || press.altKey || press.shiftKey || start !== end) {
        return null;
    }
    if (press.key === "ArrowUp") {
        return start === 0 ? "older" : null;
    }
    if (press.key === "ArrowDown") {
        return end === value.length ? "newer" : null;
    }
    return null;
}

/**
 * The messages the user sent to a session, newest first, as they typed them: a skill's call as
 * `/name …`, not what it expanded to, what it mentions as tokens, and attached
 * files apart from the text. A message another session left, or one Swarmed sent (for a schedule
 * or a watch, when a usage limit reset, to go on after an error, or with a pull request's news),
 * is not the user's words and is left out, and the same message sent again right after itself
 * is offered once. So is the first message of a session another one started (`spawned`): the
 * core records what that session's agent wrote, and what it added, as the first message.
 */
export function sentMessages(events: AgentEvent[], spawned = false): Draft[] {
    const first = spawned ? events.findIndex((event) => event.type === "user_message") : -1;
    const sent: Draft[] = [];
    for (const event of events.filter((_, index) => index !== first).toReversed()) {
        const typed =
            event.type === "user_message" &&
            event.scheduled === undefined &&
            event.watched === undefined &&
            event.pull_fix === undefined &&
            event.at_reset !== true &&
            event.after_error !== true;
        if (!typed || isFromSession(event.text)) {
            continue;
        }
        // Images pasted into it are files of the session's by now, and come back as such; the
        // sessions, pull requests and issues it mentions come back as their tokens.
        const { text, files } = splitFiles(event.text);
        const message = { text: typedAgain(text), files, images: [] };
        const last = sent.at(-1);
        if (!(last && sameDraft(last, message))) {
            sent.push(message);
        }
    }
    return sent;
}

/** Whether two lists hold the same, by what `of` says of each. */
function sameBy<T>(ones: readonly T[], others: readonly T[], of: (one: T) => unknown): boolean {
    return (
        ones.length === others.length &&
        ones.every((one, index) => {
            const other = others[index];
            return other !== undefined && of(one) === of(other);
        })
    );
}

/**
 * Whether two drafts hold the same text, the same files, the same pasted images and the same photos
 * being made.
 */
export function sameDraft(one: Draft, other: Draft): boolean {
    return (
        one.text === other.text &&
        sameBy(one.files, other.files, (file) => file) &&
        sameBy(one.images, other.images, ({ key }) => key) &&
        sameBy(one.making ?? [], other.making ?? [], ({ id }) => id)
    );
}

/** Where going through the messages sent stands. */
export interface Browsing {
    /** The messages that can be brought back, newest first, as they were when ↑ was pressed. */
    sent: Draft[];
    /** Which of them is in the box: 0 the newest, -1 none, which is the draft. */
    at: number;
    /** What was in the box before the first ↑, which ↓ past the newest brings back. */
    draft: Draft;
    /** What the box was given last. Anything else in it means the user has typed since. */
    shown: Draft;
}

/**
 * Where going `direction` from `browsing` leads, with the box holding `now`, or `null` if the
 * key brings nothing back and is left to move the caret. A box that holds something other than
 * what browsing put there was typed in: that ends browsing, and ↑ starts again from the newest
 * message, with what is in the box now as the draft. The list is only worked out (`sentNow`)
 * when browsing starts. A message is shown as `typedAgain` makes it, and kept so: shown again,
 * it is made from that, so that what the first time took in (a paste's token, say) is not
 * taken in twice.
 */
export function browse(
    browsing: Browsing | null,
    direction: Direction,
    now: Draft,
    sentNow: () => Draft[],
    typedAgain: (sent: Draft) => Draft = (sent) => sent,
): Browsing | null {
    const going = browsing && sameDraft(browsing.shown, now) ? browsing : null;
    if (!going) {
        const sent = direction === "older" ? sentNow() : [];
        return shownAt({ sent, at: 0, draft: now, shown: now }, 0, typedAgain);
    }
    const at = going.at + (direction === "older" ? 1 : -1);
    if (at < -1) {
        return null;
    }
    return at === -1 ? { ...going, at, shown: going.draft } : shownAt(going, at, typedAgain);
}

/** `browsing` showing the message sent at `at`, as `typedAgain` makes it; `null` if none is. */
function shownAt(
    browsing: Browsing,
    at: number,
    typedAgain: (sent: Draft) => Draft,
): Browsing | null {
    const sent = browsing.sent[at];
    if (!sent) {
        return null;
    }
    const shown = typedAgain(sent);
    return { ...browsing, sent: browsing.sent.with(at, shown), at, shown };
}

/** Where the caret goes in a message brought back: where the next press of the same key works. */
export function caretAfter(direction: Direction, text: string): number {
    // Going back, at the very start; going on, at the very end.
    return direction === "older" ? 0 : text.length;
}
