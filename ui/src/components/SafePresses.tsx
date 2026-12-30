import { type ReactNode, type SyntheticEvent, useLayoutEffect, useRef } from "react";
import { type Finger, lifted, pressMeant, pressTold, wentDown } from "../safePress";
import { useCovered } from "./touch";
import { whenMoved } from "./whenMoved";

/**
 * Stops the presses that were not meant for what it holds (`pressMeant`): a request comes by
 * itself, or takes the place of the one just answered, and may do so under a finger that is
 * already on its way down to something else. Its key is the request's, so each starts anew. So does
 * one that was drawn all along, each time what lay over it is gone (`Covered`): a conversation that
 * closes by itself bares the list under a finger on its way to the conversation's own buttons. And
 * so does one that was `off`, as what was missed meanwhile comes in just then and can move it, and
 * one that something beside it has `moved`, each time that changes. One that `roams` can be moved by
 * whoever asks, without a word, and starts anew each time it was: it does not fade in then.
 * A pointer's button counts as a finger, where this stands round something in the desktop's window
 * too: what a view or an app asks, which chooses when it does (`AskedBar`).
 * Nothing is disabled meanwhile, which would redraw the buttons a moment later: they only fade
 * in (`request-settles`).
 */
export function SafePresses({
    off = false,
    moved = null,
    roams = false,
    children,
}: {
    off?: boolean;
    moved?: string | null;
    roams?: boolean;
    children: ReactNode;
}) {
    const since = useRef(Number.POSITIVE_INFINITY);
    const fingers = useRef<Finger[]>([]);
    const box = useRef<HTMLDivElement>(null);
    const covered = useCovered();
    // In the very commit that puts it within reach again, before a press can land on it. Not as it
    // is covered: what lies over it may be a dialog it opened itself, whose presses pass through here.
    // biome-ignore lint/correctness/useExhaustiveDependencies: anew whenever `moved` changes
    useLayoutEffect(() => {
        if (!(covered || off)) {
            since.current = performance.now();
        }
    }, [covered, off, moved]);
    useLayoutEffect(() => {
        if (!roams || box.current === null) {
            return;
        }
        return whenMoved(box.current, () => {
            // Never sooner than it is within reach.
            since.current = Math.max(since.current, performance.now());
        });
    }, [roams]);
    useLayoutEffect(() => {
        // Heard on the whole page: a finger is lifted wherever it has gone since.
        const up = (event: PointerEvent) => {
            fingers.current = lifted(fingers.current, event.pointerId, event.timeStamp);
        };
        document.addEventListener("pointerup", up, true);
        document.addEventListener("pointercancel", up, true);
        return () => {
            document.removeEventListener("pointerup", up, true);
            document.removeEventListener("pointercancel", up, true);
        };
    }, []);
    const stopUnmeant = (event: SyntheticEvent) => {
        if (!pressMeant(since.current, fingers.current, event.timeStamp)) {
            event.preventDefault();
            event.stopPropagation();
        }
    };
    return (
        <div
            ref={box}
            className="request-safe"
            onPointerDownCapture={({ pointerId, timeStamp, isPrimary }) => {
                fingers.current = wentDown(fingers.current, pointerId, timeStamp, isPrimary);
            }}
            // Told before the click, and what gives a field the keyboard.
            onMouseDownCapture={stopUnmeant}
            onClickCapture={(event) => {
                stopUnmeant(event);
                fingers.current = pressTold(fingers.current);
            }}
        >
            {children}
        </div>
    );
}
