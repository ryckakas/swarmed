import type { DependencyList, EffectCallback, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";

// For tests alone, of what a part does over time. They have no page, and drawn to text a part keeps
// nothing from one drawing to the next and runs no effect. With `hooks` in the place of React's own
// (`vi.mock("react")`) it does both. What it keeps goes by the order it is asked for in, so the same
// parts are to be drawn each time, but for the last ones: those can go, and start anew if they come
// again.

interface Effect {
    on: DependencyList | undefined;
    ends: ReturnType<EffectCallback>;
}

const slots: unknown[] = [];
let next = 0;
let due: (() => void)[] = [];

/** The place of the hook called now, which holds what `first` gives until something else is put there. */
function slot<T>(first: () => T): number {
    const at = next;
    next += 1;
    if (!(at in slots)) {
        slots[at] = first();
    }
    return at;
}

function useState(first: unknown) {
    const at = slot(() => (typeof first === "function" ? first() : first));
    const set = (to: unknown) => {
        slots[at] = typeof to === "function" ? to(slots[at]) : to;
    };
    return [slots[at], set];
}

function useRef(first: unknown) {
    return slots[slot(() => ({ current: first }))];
}

function useEffect(effect: EffectCallback, on?: DependencyList) {
    const at = slot(() => null);
    due.push(() => {
        const before = slots[at] as Effect | null;
        const same = before?.on?.every((one, place) => Object.is(one, on?.[place]));
        if (!same) {
            before?.ends?.();
            slots[at] = { on, ends: effect() } satisfies Effect;
        }
    });
}

export const hooks = { useState, useRef, useEffect, useLayoutEffect: useEffect };

/** `node` drawn to text once more, with what it kept since it was drawn last, and its effects run. */
export function drawnAgain(node: ReactNode): string {
    next = 0;
    due = [];
    const html = renderToStaticMarkup(node);
    ended(slots.splice(next));
    for (const run of due) {
        run();
    }
    return html;
}

/** Takes what was drawn off the screen: its effects end, and what is drawn next starts anew. */
export function forgotten() {
    ended(slots.splice(0));
}

/** Ends the effects among what was kept in `gone`. */
function ended(gone: unknown[]) {
    for (const one of gone) {
        if (typeof one === "object" && one !== null && "ends" in one) {
            (one as Effect).ends?.();
        }
    }
}
