// Where a transcript was left, so that a session opened again comes back to it. A position in
// pixels would not do: rows out of view have only an estimated height (`content-visibility`),
// so the same `scrollTop` lands somewhere else once a transcript is drawn again. What is kept
// instead is the row at the top of the view and how far down that row the view was, and the
// view goes back to that row once it has been measured. It goes back only after every move
// of the user's is taken in, so that none is ever taken back. Kept per session, and per
// sub-agent, in the store and never on disk: after a restart a session opens at the bottom.

/** How close to the bottom, in pixels, still counts as following the conversation. */
export const FOLLOW_DISTANCE = 80;

/**
 * How close to the bottom, in pixels, is the bottom itself. Not 0: under a display's scale or a
 * zoom, `scrollTop` can stop a fraction of a pixel short of it, or past it, while the heights it
 * is compared with are rounded to whole pixels, so a view right at the bottom can read as a
 * pixel off, or a little more. The comparison is strict (`atBottom`): 2 lets a whole pixel and
 * that fraction more still count.
 */
export const AT_BOTTOM = 2;

/** Where a transcript stands: at the bottom, following what arrives, or at one of its rows. */
export type ScrollSpot =
    | { following: true }
    | {
          following: false;
          /** The row at the top of the view, by its number (`rowNumbers`). */
          row: number;
          /** How far below that row's top the view's top was, in pixels. */
          offset: number;
      };

/** At the bottom, following what arrives: where a session never opened starts. */
export const FOLLOWING: ScrollSpot = { following: true };

/** How a scroller stands, in pixels. */
export interface Scrolled {
    /** How far it is scrolled down (`scrollTop`). */
    top: number;
    /** How tall what it holds is (`scrollHeight`). */
    height: number;
    /** How tall the part in view is (`clientHeight`). */
    view: number;
}

/**
 * Whether the view is at the bottom, or less than `within` pixels from it: by default close
 * enough to follow what arrives.
 */
export function atBottom({ top, height, view }: Scrolled, within = FOLLOW_DISTANCE): boolean {
    return height - top - view < within;
}

/**
 * Where a transcript stands while something fills the screen over it (`fullView.ts`): at the row at
 * the top of its view, wherever that is, and so following nothing. What arrives meanwhile leaves
 * what its reader comes back to in place.
 */
export function heldSpot({ top }: Scrolled, row: Row | null): ScrollSpot {
    return row === null ? FOLLOWING : { following: false, row: row.number, offset: top - row.top };
}

/** How a transcript stood when something came to fill the screen over it, in pixels. */
export interface Held {
    following: boolean;
    /** How wide its view was, and how tall what it holds (`scrollHeight`). */
    width: number;
    height: number;
}

/**
 * Where it stands once that is gone, with its view `width` wide: following again only if it is
 * still at the end. Right at it, not within the follow distance, or a line that came meanwhile
 * would take the view along. Or as it was `held`, following and with nothing longer than it was:
 * what was typed in the view that filled the screen leaves the keyboard open for a moment more, over
 * the end of a conversation that nothing came to.
 */
export function letGoSpot(
    scrolled: Scrolled,
    row: Row | null,
    { held, width }: { held: Held; width: number },
): ScrollSpot {
    const asItWas = held.following && held.width === width && scrolled.height <= held.height;
    return asItWas || atBottom(scrolled, AT_BOTTOM) ? FOLLOWING : heldSpot(scrolled, row);
}

/** The class of a bar in which a view or an app asks something (`AskedBar.tsx`). */
export const ASKED_BAR = "html-view-asked";

/** From where to where something is drawn, in pixels down the window. */
export interface Drawn {
    top: number;
    bottom: number;
}

/** Whether any of `part` is in sight in `view`. What is not drawn has no height, and is not. */
export function inSight(part: Drawn, view: Drawn): boolean {
    return part.bottom > part.top && part.bottom > view.top && part.top < view.bottom;
}

/** A row as it is laid out: its number (`rowNumbers`), and its top in the scroller's content. */
export interface Row {
    number: number;
    top: number;
}

/**
 * How a view moved: which way, whether it was following what arrives before it did, and
 * whether the user moved it (`userMoved`).
 */
export interface Move {
    up: boolean;
    following: boolean;
    user: boolean;
}

/**
 * Where a transcript stands once its view moved, from how it is scrolled, the row at the top of
 * its view (`null` if there is none to name) and how it moved. At the bottom it follows,
 * wherever its rows are. Within the follow distance of it too, unless the move went up and the
 * view is not right at the bottom: while an answer is written, the first pixels of a scroll up
 * are the user leaving the bottom, and following would pull the view back down with every piece
 * that arrives. A view that was following and moved down still follows, however far the bottom
 * went on: no one leaves the bottom going down, and the browser moves a view down by itself, to
 * keep what is in view in place as rows above it are measured, in the same frame as more of the
 * reply arrives below it.
 *
 * A view that was following and moved up, not by the user (`userMoved`), still follows too:
 * the browser moved it. It keeps `scrollTop` within a list that is shorter for a moment, as
 * when the rows at its bottom are swapped at a turn's end, and WebKit can tell of that clamp
 * only once the list grew again, when it reads as a scroll up away from the bottom. Nothing in
 * the numbers tells it from a scroll; only where the move came from, and when, can. The cost,
 * only in the moment right after rows changed: a scroll up with no wheel, key or pointer, by
 * assistive technology, by Tab from the message box to a row or by Show pressed from the
 * keyboard, does not leave the bottom while following.
 */
export function spotOf(scrolled: Scrolled, row: Row | null, move: Move): ScrollSpot {
    const following = move.up
        ? atBottom(scrolled, AT_BOTTOM) || (move.following && !move.user)
        : move.following || atBottom(scrolled);
    if (following || row === null) {
        return FOLLOWING;
    }
    return { following: false, row: row.number, offset: scrolled.top - row.top };
}

/** What a look at a transcript whose rows changed size finds, in pixels down its content. */
export interface Look {
    /** Whether it is the first look since the transcript was drawn. */
    first: boolean;
    /** How it is scrolled now. */
    scrolled: Scrolled;
    /** Where the view was last known to be: put there for its spot, or scrolled there. */
    last: number;
    /** Whether a move of the view now would be the user's (`userMoved`). */
    user: boolean;
    /** Whether something fills the screen over it (`heldSpot`): no move of it is the user's then. */
    held: boolean;
    /** The row at the top of the view now; asked only when the view moved. */
    rowAtTop(): Row | null;
    /** Where a row is now, by its number, or `null` when it is not drawn. */
    rowTop(row: number): number | null;
}

/** Where a look puts the view: at the bottom, at a point, or nowhere, leaving it where it is. */
export type Placement = number | "bottom" | null;

/**
 * Where the view goes for `spot` now that rows changed size, and the spot it then stands at.
 * A view a pixel or more from where it was last known to be (`movedFrom`) was moved by the
 * user, or by the browser: keeping what is in view in place as rows above it changed size
 * (`overflow-anchor`, which a following view does without), or keeping `scrollTop` within a
 * list that was shorter for a moment. It stands at the spot that move comes to (`spotOf`) even
 * if its scroll event is still to come: that scroll is taken in first, or the view would be put
 * back, as when it came in the same frame as a reply's piece. A following view the browser
 * moved up still follows. Then the view goes to the bottom to follow, or to its row's top and
 * the offset, once that row is measured. A row that is not drawn leaves the view where it is,
 * except on the first look, which then shows the latest.
 *
 * A view that is held goes back to its spot from any move: the browser made it, as with the list
 * shorter than its view for as long as the phone lies on its side.
 */
export function placeFor(spot: ScrollSpot, look: Look): { spot: ScrollSpot; top: Placement } {
    const { first, scrolled, last } = look;
    const moved = !(first || look.held) && movedFrom(last, scrolled.top);
    const move = { up: scrolled.top < last, following: spot.following, user: look.user };
    const at = moved ? spotOf(scrolled, look.rowAtTop(), move) : spot;
    if (at.following) {
        return { spot: at, top: "bottom" };
    }
    const rowTop = look.rowTop(at.row);
    if (rowTop === null) {
        return first ? { spot: FOLLOWING, top: "bottom" } : { spot: at, top: null };
    }
    const target = rowTop + at.offset;
    return { spot: at, top: Math.abs(target - scrolled.top) >= 1 ? target : null };
}

/**
 * Whether a view last known at `last` and now at `top` was moved: by a pixel or more. Less is
 * the browser rounding where the view was put to the display's pixels after the hook read it
 * back (put at 188.5, it stands at 188 when its scroll event comes), and no one's move. Taken
 * as one, it was a move up, and a reply grown since left the view short of the bottom.
 */
export function movedFrom(last: number, top: number): boolean {
    return Math.abs(top - last) >= 1;
}

/**
 * How long, in milliseconds, a wheel turned up, a key that scrolls up or a pointer let go still
 * counts as the user moving the view: a scroll's events come a few frames after what made it,
 * and a wheel's glide goes on after its last turn.
 */
export const USER_MOVE_MS = 500;

/**
 * How long, in milliseconds, after one scroll of a finger's glide the next can come and still be
 * of the same glide. A glide scrolls in every frame, but a frame can take long while a reply is
 * written and its rows are measured.
 */
export const GLIDE_MS = 200;

/**
 * How long, in milliseconds, after rows changed a move up from the bottom can still be the
 * browser's: its scroll can be told a few frames after the change that made it.
 */
export const SETTLE_MS = 500;

/**
 * The user's hand on a transcript, as far as moving its view goes. Asked only in the moment
 * right after rows changed (`userMoved`), when the browser may move the view by itself. A hand
 * counted when it is not there costs only what was before: a turn's end can lose following.
 * One missed would keep the user at the bottom however they scrolled, so it is counted wide.
 * An ask for the latest message, or a fold opened or closed, ends what it did before
 * (`forgetMoves`).
 */
export interface Hand {
    /** Until when, by `performance.now()`, the last wheel, key, finger or pointer let go counts. */
    until: number;
    /**
     * Whether the last to move the view was a finger, whose scrolls each keep the hand on it for
     * the next (`glided`). Absent where none ever was, as with a mouse.
     */
    gliding?: boolean;
    /**
     * Whether the main pointer button is held down on the transcript: dragging its scrollbar or
     * a selection, or clicking what scrolls a row into view, such as a message folded again
     * (`MessageFold`). The cost: while it is held, as while selecting text in the transcript, a
     * turn's end can lose following as before.
     */
    held: boolean;
    /**
     * Whether the pointer rests on a frame in the transcript, an HTML view or an MCP app: a
     * wheel over one goes to the frame's own document, and the scroll then passes on to the
     * transcript with no wheel heard here. The cost: a turn's end while the pointer rests on a
     * view can lose following as before.
     */
    framed: boolean;
}

/**
 * `hand` once the user asked for the latest message, by sending or by answering the agent, or
 * with the latest-message button, or opened or closed a fold in the transcript: none of these is
 * their hand moving the view, so what their wheel, key or pointer let go did before no longer
 * counts. Asking for the latest, they asked to be at the bottom and follow: otherwise a click on
 * Approve plan would still be their hand when WebKit tells of the clamp the prompt left as it
 * went, read as a scroll up away from the bottom, and following would end. A fold, such as a
 * tool call's, only grows or shrinks below its line, yet WebKit moves a following view up by
 * that line, exactly, as the fold's body is first drawn, as if the list were shorter by it for a
 * moment; the click that opened it would make that move the user's. The cost: a wheel turned up
 * just before a fold is opened, whose scroll is told only after, does not leave the bottom. A
 * button still held or a pointer resting on a frame still counts: nothing would tell of either
 * again while the pointer stays where it is.
 */
export function forgetMoves(hand: Hand): Hand {
    return { ...hand, until: 0 };
}

/**
 * `hand` once a finger moved on the transcript at `now`, by `performance.now()`. The browser
 * takes a finger that pans over from the page at once and says the pointer is gone
 * (`pointercancel`), though it stays on the glass for as long as the reader likes: only its
 * moves still tell of it, a few times a second.
 */
export function panned(hand: Hand, now: number): Hand {
    return { ...hand, gliding: true, until: Math.max(hand.until, now + USER_MOVE_MS) };
}

/**
 * `hand` once the view moved at `now`. While a finger's hand is on it, the move is of the
 * finger's pan or of the glide it left the view in, which goes on for seconds with nothing
 * touching the glass: each move keeps the hand there for the next (`GLIDE_MS`), so that a reply
 * written meanwhile does not take the reader back to the bottom. The first gap ends it. The cost
 * is the one every hand has: a turn that ends during a glide can lose following.
 */
export function glided(hand: Hand, now: number): Hand {
    if (!hand.gliding || now >= hand.until) {
        return hand;
    }
    return { ...hand, until: Math.max(hand.until, now + GLIDE_MS) };
}

/** Whether the user's hand is on the view at `now`, by `performance.now()`. */
export function byHand(hand: Hand, now: number): boolean {
    return hand.held || hand.framed || now < hand.until;
}

/**
 * Whether a move of the view at `now` is the user's: their hand is on it, or no rows changed
 * in the moment before (`SETTLE_MS` since `changedAt`), when the browser has no cause to move
 * it. Every time is by `performance.now()`.
 */
export function userMoved(hand: Hand, changedAt: number, now: number): boolean {
    return byHand(hand, now) || now - changedAt >= SETTLE_MS;
}

/** Whether a key pressed, with Shift held or not, scrolls a view up. */
export function scrollsUp(key: string, shift: boolean): boolean {
    return key === "ArrowUp" || key === "PageUp" || key === "Home" || (key === " " && shift);
}

/**
 * Which of `count` rows, in order from the top, is at the top of a view scrolled to `top`:
 * the last whose top is at or above it, found by halving, since a transcript can have
 * thousands of rows and is measured on every scroll. 0 when the first is below it too.
 */
export function rowAtTop(count: number, topOf: (index: number) => number, top: number): number {
    let low = 0;
    let high = count - 1;
    let found = 0;
    while (low <= high) {
        const middle = Math.floor((low + high) / 2);
        if (topOf(middle) <= top) {
            found = middle;
            low = middle + 1;
        } else {
            high = middle - 1;
        }
    }
    return found;
}

/**
 * What the store keeps a transcript's spot under, and the tokens of the turn under way in it:
 * its session, and its sub-agent if it is one's.
 */
export function scrollKey(sessionId: number, subAgent: string | null = null): string {
    return subAgent === null ? String(sessionId) : `${sessionId}/${subAgent}`;
}

/**
 * `kept` without what it keeps by `scrollKey` for sessions `sessionIds`, sub-agents' included;
 * the same object if it had none.
 */
export function withoutPlaces<T>(kept: Record<string, T>, sessionIds: number[]): Record<string, T> {
    const gone = new Set(sessionIds.map(String));
    const entries = Object.entries(kept);
    const left = entries.filter(([key]) => !gone.has(key.split("/")[0] ?? key));
    return left.length === entries.length ? kept : Object.fromEntries(left);
}
