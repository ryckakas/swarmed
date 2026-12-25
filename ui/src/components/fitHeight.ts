import { type RefObject, useEffect } from "react";

/**
 * Sizes the message box to what it holds, up to the limit the stylesheet sets. It is measured
 * at its least height, while what holds it keeps its own: a box shorter for that moment gave
 * the transcript above it more room, which scrolled one at its bottom up by as much, and it
 * stopped following the reply as the user typed (`useScrollSpot`).
 */
export function fitHeight(element: HTMLTextAreaElement) {
    const holder = element.parentElement;
    if (!holder) {
        return;
    }
    const held = holder.style.minHeight;
    holder.style.minHeight = `${holder.getBoundingClientRect().height}px`;
    element.style.height = "auto";
    element.style.height = `${element.scrollHeight}px`;
    holder.style.minHeight = held;
}

/**
 * Sizes the message box again as it is drawn wider or narrower, as a pane of split view is when
 * the panes are arranged anew: what it holds, or its placeholder, wraps on other lines there.
 * Only a change of width counts, so that the height it sets does not call it again.
 */
export function useFitOnResize(own: RefObject<HTMLTextAreaElement | null>) {
    useEffect(() => {
        const element = own.current;
        if (!element) {
            return;
        }
        // Unknown until the observer first reports, which it does as it starts.
        let width: number | null = null;
        const observer = new ResizeObserver((entries) => {
            const now = entries[0]?.contentBoxSize[0]?.inlineSize ?? null;
            if (now !== width) {
                width = now;
                fitHeight(element);
            }
        });
        observer.observe(element);
        return () => observer.disconnect();
    }, [own]);
}
