import { type RefObject, useLayoutEffect, useRef, useState } from "react";
import {
    FOLLOWING,
    forgetMoves,
    glided,
    type Hand,
    type Held,
    heldSpot,
    type Look,
    letGoSpot,
    movedFrom,
    panned,
    placeFor,
    type Row,
    rowAtTop,
    type Scrolled,
    type ScrollSpot,
    scrollsUp,
    spotOf,
    USER_MOVE_MS,
    userMoved,
} from "./scrollSpot";
import { useStore } from "./store";

/** What a transcript's scrolling comes to: whether it is at the bottom, and the way back there. */
export interface ScrollControl {
    /** Whether the view is at the bottom, following what arrives. */
    atEnd: boolean;
    /** Goes to the latest message and follows the conversation again. */
    toLatest(): void;
    /** For the scroller's `onScroll`. */
    onScroll(): void;
}

/**
 * Keeps a transcript where its reader left it: at the bottom, following what arrives, or at the
 * row they scrolled to, kept under `place` when the transcript goes and taken up again when it
 * comes back. Rows out of view have only an estimated height, so the list grows as they are
 * measured; watching its size keeps the view at its spot through that too, and watching the
 * view's own size keeps it there as what is above or below the transcript comes and goes.
 * Every move of the view the hook did not make stands for a spot of its own: taken in when its
 * scroll event comes, or before the view is placed if rows changed size first (`placeFor`).
 * But in the moment right after rows changed, size or which there are, a following view leaves
 * the bottom only when the user moves it up, by a wheel, a key, a finger and the glide it leaves
 * (`panned`, `glided`), a pointer held on it or one resting on a frame in it (`watchHand`,
 * `userMoved`). Any other move up then is the browser's,
 * as it keeps `scrollTop` within a list that is shorter for a moment while the rows at its
 * bottom are swapped at a turn's end, and the view goes straight back to the bottom (`spotOf`).
 * Nor is the browser let move a following view to keep what is in view in place (`anchorFor`).
 * A message sent from the box goes to the latest too, and so does an answer to the agent's
 * request (`askLatest`). That ask, like the latest-message button, ends what the user's hand
 * did before it (`forgetMoves`): a click on Approve plan is not then a hand on the view when
 * WebKit tells of the clamp the prompt left as it went, and the view goes back to the bottom.
 * So does a fold opened or closed in the transcript, which is a change of rows too
 * (`watchFolds`): WebKit moves a following view up by a fold's line as its body is first drawn.
 *
 * While it is `held`, as something fills the screen over it, it stays at the row it is at, whatever
 * arrives, is asked for (`askLatest`) or moves it: none of that is its reader's (`heldSpot`). Let
 * go, it follows again only if it is still at the end (`letGoSpot`).
 */
export function useScrollSpot(
    scroller: RefObject<HTMLDivElement | null>,
    { sessionId, place, held }: { sessionId: number; place: string; held: boolean },
): ScrollControl {
    // Read once: the caller keys each transcript by its session or sub-agent, so it is new for each.
    const kept = useRef<Kept>({ spot: useStore.getState().scrolls[place] ?? FOLLOWING, last: 0 });
    const [atEnd, setAtEnd] = useState(kept.current.spot.following);
    // Only an ask made while the transcript is drawn moves it; one before it was is no ask.
    const asked = useStore((state) => state.latestAsked[place] ?? 0);
    const seen = useRef(asked);
    const hand = useRef<Hand>({ until: 0, held: false, framed: false });
    // When rows last changed, size or which there are, by `performance.now()`.
    const changed = useRef(Number.NEGATIVE_INFINITY);
    useHeld(scroller, held, { kept, setAtEnd });

    useLayoutEffect(() => {
        const element = scroller.current;
        return element ? watchHand(element, hand.current) : undefined;
    }, [scroller]);

    useLayoutEffect(() => {
        const element = scroller.current;
        const list = element?.firstElementChild;
        if (!(element && list)) {
            return;
        }
        let first = true;
        const settle = () => {
            const now = performance.now();
            changed.current = now;
            placeView(element, list, kept.current, {
                first,
                user: userMoved(hand.current, now, now),
            });
            first = false;
            anchorFor(element, kept.current.spot);
            setAtEnd(kept.current.spot.following);
        };
        settle();
        const observer = new ResizeObserver(settle);
        observer.observe(list);
        observer.observe(element);
        // Rows come and go in a commit, and this is told in a microtask after it: before the
        // scroll the browser made as the list was shorter for a moment can be handled, though
        // the size it comes to may be told only later.
        const rows = new MutationObserver(() => {
            changed.current = performance.now();
        });
        rows.observe(list, { childList: true });
        const folds = watchFolds(list, hand.current, changed);
        return () => {
            folds();
            observer.disconnect();
            rows.disconnect();
            useStore.getState().keepScroll(sessionId, place, kept.current.spot);
        };
    }, [scroller, sessionId, place]);

    useLayoutEffect(() => {
        const meant = asked !== seen.current && !held;
        seen.current = asked;
        if (meant) {
            kept.current = latest(scroller.current, kept.current, hand.current);
            setAtEnd(true);
        }
    }, [asked, held, scroller]);

    const onScroll = () => {
        const element = scroller.current;
        const list = element?.firstElementChild;
        // One to where the view was last known to be says nothing new: the hook put it there,
        // or took that move in already. Any other is taken in, even in a frame where rows grew.
        if (!(element && list && scrolledSince(kept.current, element))) {
            return;
        }
        const top = element.scrollTop;
        const now = performance.now();
        Object.assign(hand.current, glided(hand.current, now));
        const user = userMoved(hand.current, changed.current, now);
        const move = { up: top < kept.current.last, following: kept.current.spot.following, user };
        const spot = spotOf(scrolledOf(element), rowAt(element, list), move);
        // A move up the user did not make, from the bottom, was the browser's: back down at once.
        const back = move.up && !user && spot.following;
        kept.current = { spot, last: back ? put(element, element.scrollHeight) : top };
        anchorFor(element, kept.current.spot);
        setAtEnd(kept.current.spot.following);
    };

    const toLatest = () => {
        kept.current = latest(scroller.current, kept.current, hand.current);
        setAtEnd(true);
    };

    return { atEnd, toLatest, onScroll };
}

/** What the hook keeps between looks. */
interface Kept {
    /** Where the transcript stands. */
    spot: ScrollSpot;
    /** Where the view was last known to be: put there by the hook, or scrolled there. */
    last: number;
    /** How it stood as it came to be held (`useHeld`); absent while it is not. */
    held?: Held;
}

/**
 * Whether the view moved since it was last known where it is. Not while it is held, when that is
 * none of its reader's moves, and it goes back as soon as it can (`placeFor`).
 */
function scrolledSince(kept: Kept, element: HTMLElement): boolean {
    return kept.held === undefined && movedFrom(kept.last, element.scrollTop);
}

/**
 * Puts the view where `placeFor` says now that rows changed size, and keeps what that came to:
 * on the first look since the transcript was drawn or a later one, and whether a move of the
 * view would be the user's (`userMoved`).
 */
function placeView(
    element: HTMLElement,
    list: Element,
    kept: Kept,
    look: Pick<Look, "first" | "user">,
) {
    const placing = placeFor(kept.spot, {
        ...look,
        held: kept.held !== undefined,
        scrolled: scrolledOf(element),
        last: kept.last,
        rowAtTop: () => rowAt(element, list),
        rowTop: (row) => topOfRow(element, list, row),
    });
    const wanted = placing.top === "bottom" ? element.scrollHeight : placing.top;
    kept.spot = placing.spot;
    kept.last = wanted === null ? element.scrollTop : put(element, wanted);
}

/** Holds a transcript at the row it is at for as long as it is `held`, and then lets it go. */
function useHeld(
    scroller: RefObject<HTMLDivElement | null>,
    held: boolean,
    { kept, setAtEnd }: { kept: RefObject<Kept>; setAtEnd: (atEnd: boolean) => void },
) {
    useLayoutEffect(() => {
        const element = scroller.current;
        const list = element?.firstElementChild;
        const { spot, held: stood } = kept.current;
        if (!(element && list) || held === (stood !== undefined)) {
            return;
        }
        kept.current =
            stood === undefined ? hold(element, list, spot.following) : letGo(element, list, stood);
        anchorFor(element, kept.current.spot);
        setAtEnd(kept.current.spot.following);
    }, [scroller, held, kept, setAtEnd]);
}

/** What the hook keeps as a transcript comes to be held, which was `following` or not. */
function hold(element: HTMLElement, list: Element, following: boolean): Kept {
    return {
        spot: heldSpot(scrolledOf(element), rowAt(element, list)),
        last: element.scrollTop,
        held: { following, width: element.clientWidth, height: element.scrollHeight },
    };
}

/** What the hook keeps once a transcript that was held is let go, following again or where it is. */
function letGo(element: HTMLElement, list: Element, held: Held): Kept {
    const at = { held, width: element.clientWidth };
    const spot = letGoSpot(scrolledOf(element), rowAt(element, list), at);
    const last = spot.following ? put(element, element.scrollHeight) : element.scrollTop;
    return { spot, last };
}

/**
 * What the hook moves of a scroller: where it is scrolled, how tall what it holds is, and
 * whether the browser keeps what is in view in place. An `HTMLElement` is one.
 */
interface Scroller {
    scrollTop: number;
    readonly scrollHeight: number;
    readonly style: { overflowAnchor: string };
}

/**
 * Goes to the bottom, to follow what arrives, and says what the hook keeps then. The user asked
 * for it, so what their hand did before ends (`forgetMoves`), in the very `hand` the listeners
 * of `watchHand` write to. Exported for its test.
 */
export function latest(element: Scroller | null, kept: Kept, hand: Hand): Kept {
    Object.assign(hand, forgetMoves(hand));
    if (!element) {
        return { spot: FOLLOWING, last: kept.last };
    }
    anchorFor(element, FOLLOWING);
    return { spot: FOLLOWING, last: put(element, element.scrollHeight) };
}

/**
 * Watches for a fold opened or closed in the list (`toggle`, which a `<details>` such as a tool
 * call's tells, and which reaches the list only while captured, as it does not bubble). Rows
 * changed then (`changed`), and what the user's hand let go before ends (`forgetMoves`): the
 * press or key that toggled it moved nothing. WebKit moves a following view up by the fold's
 * line as its body is first drawn, and tells of that move before the size the list grew to, so
 * that neither `changed` nor the ResizeObserver has heard of the change yet: the click that
 * opened it, or nothing changed lately, would make the move the user's, and following would
 * end. Says how to stop watching. Exported for its test.
 */
export function watchFolds(
    list: Pick<EventTarget, "addEventListener" | "removeEventListener">,
    hand: Hand,
    changed: { current: number },
) {
    const toggled = () => {
        changed.current = performance.now();
        Object.assign(hand, forgetMoves(hand));
    };
    list.addEventListener("toggle", toggled, { capture: true });
    return () => list.removeEventListener("toggle", toggled, { capture: true });
}

/** A listener the hook adds: on what, for which event, and what it does. */
type Heard = [EventTarget, string, (event: Event) => void];

/**
 * Watches for the user's hand on the scroller, in `hand`: a wheel turned up over it, a key that
 * scrolls up pressed for it (`keyScrollsUp`), a finger moving on it (`panned`), the main pointer
 * button held down on it, each counted a while after (`USER_MOVE_MS`), and the pointer resting on
 * a frame in it. Nothing heard is held up, so the browser scrolls without waiting for it. Says how
 * to stop watching.
 */
function watchHand(element: HTMLElement, hand: Hand): () => void {
    const lasts = () => {
        hand.until = performance.now() + USER_MOVE_MS;
    };
    const wheel = (event: Event) => {
        if (event instanceof WheelEvent && event.deltaY < 0) {
            lasts();
        }
    };
    const key = (event: Event) => {
        if (keyScrollsUp(element, event)) {
            lasts();
        }
    };
    const finger = () => {
        Object.assign(hand, panned(hand, performance.now()));
    };
    const heard: Heard[] = [
        [element, "wheel", wheel],
        [element, "touchmove", finger],
        [document, "keydown", key],
        ...buttonHeard(element, hand, lasts),
        ...framesHeard(element, hand),
    ];
    for (const [target, type, listener] of heard) {
        target.addEventListener(type, listener, { passive: true });
    }
    return () => {
        for (const [target, type, listener] of heard) {
            target.removeEventListener(type, listener);
        }
    };
}

/**
 * What tells of the main pointer button held down on the scroller, and let go: anywhere, so on
 * the window, and by what can swallow its letting go on macOS, a context menu opening or the
 * window losing the focus. Letting go counts a while after (`lasts`).
 */
function buttonHeard(element: HTMLElement, hand: Hand, lasts: () => void): Heard[] {
    const letGo = () => {
        if (hand.held) {
            hand.held = false;
            lasts();
        }
    };
    const held = (event: Event) => {
        if (event instanceof MouseEvent && event.button === 0) {
            hand.held = true;
        }
    };
    return [
        [element, "pointerdown", held],
        [window, "pointerup", letGo],
        [window, "pointercancel", letGo],
        [window, "contextmenu", letGo],
        [window, "blur", letGo],
    ];
}

/**
 * What tells of the pointer resting on a frame in the scroller. Over anything else in it, the
 * pointer is off any frame, in case leaving one went unheard, as when the frame went from under
 * it.
 */
function framesHeard(element: HTMLElement, hand: Hand): Heard[] {
    const over = (event: Event) => {
        hand.framed = event.target instanceof HTMLIFrameElement;
    };
    const out = (event: Event) => {
        if (event.target instanceof HTMLIFrameElement) {
            hand.framed = false;
        }
    };
    return [
        [element, "pointerover", over],
        [element, "pointerout", out],
    ];
}

/**
 * Whether `event` is a key that scrolls up pressed for the transcript in `element`: inside it,
 * or with nothing focused, as after a click on its plain text, when the browser scrolls what was
 * clicked last though the key never reaches it.
 */
function keyScrollsUp(element: HTMLElement, event: Event): boolean {
    if (!(event instanceof KeyboardEvent && scrollsUp(event.key, event.shiftKey))) {
        return false;
    }
    const focused = document.activeElement;
    const loose = focused === null || focused === document.body;
    return loose || (event.target instanceof Node && element.contains(event.target));
}

/**
 * Lets the browser keep what is in view in place as rows above it change size
 * (`overflow-anchor`) only while the view is not following. Scrolled up, that keeps the user's
 * row still as rows near it are measured. At the bottom there is nothing to keep: the hook puts
 * the view at the bottom whatever grew. And a move the browser made there just after the user
 * clicked or turned the wheel could not be told from theirs (`byHand`): one up, as rows above
 * the view were measured shorter in a frame where the reply grew below it, would read as the
 * user leaving.
 */
function anchorFor(element: Scroller, spot: ScrollSpot) {
    element.style.overflowAnchor = spot.following ? "none" : "";
}

/** Scrolls to `top`, and says where that came to, which the browser keeps within bounds. */
function put(element: Scroller, top: number): number {
    element.scrollTop = top;
    return element.scrollTop;
}

function scrolledOf(element: HTMLElement): Scrolled {
    return { top: element.scrollTop, height: element.scrollHeight, view: element.clientHeight };
}

/** Where an element's top is in the scroller's content, whichever element it is positioned by. */
function contentTop(element: HTMLElement, row: Element): number {
    return (
        row.getBoundingClientRect().top - element.getBoundingClientRect().top + element.scrollTop
    );
}

/** The row at the top of the view, if it is one of the conversation's, which have numbers. */
function rowAt(element: HTMLElement, list: Element): Row | null {
    const rows = list.children;
    const topOf = (index: number) => {
        const row = rows[index];
        return row ? contentTop(element, row) : 0;
    };
    const index = rowAtTop(rows.length, topOf, element.scrollTop);
    const number = rows[index]?.getAttribute("data-row");
    return number ? { number: Number(number), top: topOf(index) } : null;
}

/** Where the row numbered `number` is now, or `null` when it is not drawn. */
function topOfRow(element: HTMLElement, list: Element, number: number): number | null {
    const row = list.querySelector(`:scope > [data-row="${number}"]`);
    return row ? contentTop(element, row) : null;
}
