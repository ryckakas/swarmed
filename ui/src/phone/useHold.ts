import {
    createContext,
    type MouseEvent,
    type PointerEvent,
    type RefObject,
    useContext,
    useEffect,
    useLayoutEffect,
    useRef,
    useState,
} from "react";
import { useCovered } from "../components/touch";
import { Fingers } from "./hold";

/** The fingers on the phone screens (`hold.ts`); `null` anywhere else. */
export const OnGlass = createContext<Fingers | null>(null);

/**
 * Tells `fingers` what `page` hears of them, and stops the presses there that are nobody's, before
 * anything in it hears of either. Returns what ends that.
 */
export function heardOn(page: EventTarget, fingers: Fingers): () => void {
    const over = new AbortController();
    const early = { capture: true, signal: over.signal };
    const hear = <E extends Event>(type: string, does: (event: E) => void, passive = false) =>
        page.addEventListener(type, does as (event: Event) => void, { ...early, passive });
    hear<globalThis.PointerEvent>("pointerdown", (event) =>
        fingers.down({
            id: event.pointerId,
            x: event.clientX,
            y: event.clientY,
            at: event.timeStamp,
            alone: event.isPrimary,
            touches: event.pointerType !== "mouse",
        }),
    );
    const moved = (event: globalThis.PointerEvent) =>
        fingers.moved(event.pointerId, event.clientX, event.clientY);
    hear("pointermove", moved, true);
    for (const lifts of ["pointerup", "pointercancel"]) {
        hear<globalThis.PointerEvent>(lifts, ({ pointerId, timeStamp }) =>
            fingers.up(pointerId, timeStamp),
        );
    }
    hear("scroll", (event) => fingers.scrolled(event.timeStamp, event.target), true);
    // The first is told before the click, and is what takes the keyboard from a field.
    for (const press of ["mousedown", "click", "contextmenu"]) {
        hear(press, (event) => {
            const within = (box: unknown) => event.composedPath().includes(box as EventTarget);
            if (fingers.isStray(event.timeStamp, within)) {
                event.preventDefault();
                event.stopPropagation();
            }
            if (press === "click") {
                fingers.told();
            }
        });
    }
    return () => over.abort();
}

/**
 * The fingers on this page, for as long as what calls this is drawn. Heard on the window, and once
 * for all rows.
 */
export function useFingers(): Fingers {
    const [fingers] = useState(() => new Fingers());
    useLayoutEffect(() => heardOn(window, fingers), [fingers]);
    return fingers;
}

/**
 * Has the second tap of a double tap press nothing where the first one moved the list: it does each
 * time `moved` changes, which says in words what else lies under the finger then. Not as the list is
 * first drawn, nor while something lies over it (`Covered`): the finger is on that then, and a press
 * there is meant.
 */
export function useMovedBy(moved: string) {
    const fingers = useContext(OnGlass);
    const covered = useCovered();
    const last = useRef(moved);
    useLayoutEffect(() => {
        if (last.current !== moved && !covered) {
            fingers?.changed(performance.now());
        }
        last.current = moved;
    }, [fingers, moved, covered]);
}

/**
 * Has a tap that stops `box` from gliding press nothing in it. For a box that only a finger moves:
 * see `Fingers.stopsOnly`.
 */
export function useStopsOnly(box: RefObject<HTMLElement | null>) {
    const fingers = useContext(OnGlass);
    useLayoutEffect(() => fingers?.stopsOnly(box.current), [fingers, box]);
}

/** What a row is given to hear that it is pressed long. */
export interface HeldLong {
    onPointerDown?(event: PointerEvent<HTMLElement>): void;
    onContextMenu?(event: MouseEvent<HTMLElement>): void;
}

/**
 * What a row that `onHeld` is called for spreads on itself, once it is pressed long or
 * right-clicked: whoever is on it, as the list moves, it is the row the finger went down on. The
 * browser's own menu never shows on it. Nothing for `null`.
 */
export function useHold(onHeld: (() => void) | null): HeldLong {
    const fingers = useContext(OnGlass);
    const held = useRef(onHeld);
    const callOff = useRef<() => void>(() => undefined);
    useLayoutEffect(() => {
        held.current = onHeld;
    });
    useEffect(() => () => callOff.current(), []);
    if (fingers === null || onHeld === null) {
        return {};
    }
    const more = (row: HTMLElement) => {
        // So that the focus is given back to it as the sheet goes (`useFocusBack`).
        row.focus({ preventScroll: true });
        held.current?.();
    };
    return {
        onPointerDown: ({ currentTarget }) => {
            callOff.current = fingers.hold(() => more(currentTarget));
        },
        onContextMenu: (event) => {
            event.preventDefault();
            const { currentTarget } = event;
            fingers.asksForMore(event.timeStamp, () => more(currentTarget));
        },
    };
}
