// Whether text folded to its first lines leaves some of it out: a background task's summary
// (`Background.tsx`) and a posted message (`MessageFold.tsx`) offer the rest only then.

import { type RefObject, useLayoutEffect, useState } from "react";

/**
 * Whether text folded to its first lines leaves some of it out: drawn taller than the room it
 * is given. A pixel is let pass, since the browser rounds both heights on their own.
 */
export function cutShort(drawn: number, shown: number): boolean {
    return drawn > shown + 1;
}

/**
 * Whether the folded text in `element` leaves some of it out, looked at again as it is drawn
 * wider or narrower, or at another text size. While it is open, it stays what it was when last
 * folded.
 */
export function useCutShort(
    element: RefObject<HTMLElement | null>,
    text: string,
    folded: boolean,
): boolean {
    const [cut, setCut] = useState(false);
    // biome-ignore lint/correctness/useExhaustiveDependencies: other words fold differently
    useLayoutEffect(() => {
        const shown = element.current;
        if (!(shown && folded)) {
            return;
        }
        const look = () => setCut(cutShort(shown.scrollHeight, shown.clientHeight));
        look();
        const observer = new ResizeObserver(look);
        observer.observe(shown);
        return () => observer.disconnect();
    }, [element, text, folded]);
    return cut;
}
