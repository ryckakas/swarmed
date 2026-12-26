import {
    createContext,
    type MouseEvent,
    type PointerEvent,
    useContext,
    useEffect,
    useLayoutEffect,
    useRef,
    useState,
} from "react";
import { Fingers } from "./hold";

/** The fingers on the phone screens (`hold.ts`); `null` anywhere else. */
export const OnGlass = createContext<Fingers | null>(null);

/**
 * The fingers on this page, for as long as what calls this is drawn, with the presses stopped that
 * are nobody's. Heard on the window before anything else hears of them, and once for all rows.
 */
export function useFingers(): Fingers {
    const [fingers] = useState(() => new Fingers());
    useLayoutEffect(() => {
        const down = (event: globalThis.PointerEvent) =>
            fingers.down({
                id: event.pointerId,
                x: event.clientX,
                y: event.clientY,
                at: event.timeStamp,
                alone: event.isPrimary,
                touches: event.pointerType !== "mouse",
            });
        const moved = (event: globalThis.PointerEvent) =>
            fingers.moved(event.pointerId, event.clientX, event.clientY);
        const up = (event: globalThis.PointerEvent) => fingers.up(event.pointerId, event.timeStamp);
        const scrolled = (event: Event) => fingers.scrolled(event.timeStamp);
        const stopStray = (event: Event) => {
            if (fingers.isStray(event.timeStamp)) {
                event.preventDefault();
                event.stopPropagation();
            }
            if (event.type === "click") {
                fingers.told();
            }
        };
        const over = new AbortController();
        const early = { capture: true, signal: over.signal };
        window.addEventListener("pointerdown", down, early);
        window.addEventListener("pointermove", moved, { ...early, passive: true });
        window.addEventListener("pointerup", up, early);
        window.addEventListener("pointercancel", up, early);
        window.addEventListener("scroll", scrolled, { ...early, passive: true });
        // The first is told before the click, and is what takes the keyboard from a field.
        for (const press of ["mousedown", "click", "contextmenu"]) {
            window.addEventListener(press, stopStray, early);
        }
        return () => over.abort();
    }, [fingers]);
    return fingers;
}

/**
 * Has the second tap of a double tap press nothing where the first one moved the list: it does each
 * time `moved` changes, which says in words what else lies under the finger then.
 */
export function useMovedBy(moved: string) {
    const fingers = useContext(OnGlass);
    // biome-ignore lint/correctness/useExhaustiveDependencies: told whenever `moved` changes
    useLayoutEffect(() => {
        fingers?.changed(performance.now());
    }, [fingers, moved]);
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
