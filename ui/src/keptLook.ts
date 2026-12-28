import { useEffect } from "react";
import type { AppLook, PhoneApp } from "./api/client";
import { type Look, type LookHeld, lookIsKnown, lookOf, lookText, readLook } from "./look";
import { useStore } from "./store";
import { drawIn } from "./useAppearance";

// The user's look between a page and the phone app around it (`look.ts` says what it is). The app
// keeps it for the host, gives it to the next page with its first word, and has its own screen over
// the page until that says that its screens are drawn.
//
// - The look is taken as the app's first word arrives, and drawn on the document right there, before
//   React draws anything: what an effect of React's draws may come after a frame was painted.
// - It is handed over once the page is drawn, since the colour behind the page goes with it, and
//   before the page says that its screens are drawn, so that the app has the colour as early as can
//   be. It may still come a frame later: the app sees at once that the screens are drawn, and reads
//   the look on another thread. Until the host has said all of its look, only the colour is new,
//   beside the text the app has.
// - Without a kept look, as after a pairing, the page waits a moment for the host to say it. It does
//   not wait for one in an app that keeps none: that never has one, and shows the page by itself.

/** How long the page waits at most for the host to say the look, in milliseconds. */
export const LONGEST_WAIT = 1000;

/**
 * Has `page` drawn in the look that `app` kept, as soon as the app says its first word. To be called
 * before React draws, so that nobody hears of that word earlier.
 */
export function takeKeptLook(app: PhoneApp | undefined, page: Document) {
    if (app === undefined) {
        return;
    }
    const take = () => {
        const look = drawnFrom(app.look(), page);
        if (look !== null) {
            useStore.setState({ look });
        }
    };
    app.onSaid(take);
    // In the sample it may have been said by now.
    if (app.said()) {
        take();
    }
}

/**
 * Draws `page` in the look that was `kept`, and gives that; `null` where there is none, or where it
 * cannot be drawn, with `page` in the defaults. Nothing in it may stop the page: it would do so at
 * each start again, and whoever hears of the app's first word after this never would.
 */
function drawnFrom(kept: AppLook | null, page: Document): Look | null {
    try {
        const look = kept === null ? null : readLook(kept.text);
        if (look !== null) {
            drawIn(page, look, look.custom_layout, look.stylesheet ?? "");
        }
        return look;
    } catch {
        // Not reported: what was thrown may have some of the look in it, which is in no log.
        drawIn(page, null, null, "");
        return null;
    }
}

/** The colour behind `page` as `#rrggbb`; `null` where that is not plain, or something shows through. */
export function backgroundOf(page: Document): string | null {
    return hexOf(getComputedStyle(page.body).backgroundColor);
}

/** `colour`, as the browser writes one it computed, as `#rrggbb`; `null` where it is not opaque. */
export function hexOf(colour: string): string | null {
    const parts = /^rgb\((\d+), (\d+), (\d+)\)$/.exec(colour)?.slice(1);
    return parts
        ? `#${parts.map((part) => Number(part).toString(16).padStart(2, "0")).join("")}`
        : null;
}

/** The text for `app` to keep: the look as the host said it, or else what it has, where that is one. */
function textToKeep(app: PhoneApp, held: LookHeld): string | null {
    const look = lookOf(held);
    if (look !== null) {
        return lookText(look);
    }
    return held.look === null ? null : (app.look()?.text ?? null);
}

/**
 * Has `app` keep the look the screens are drawn in, and hear once they are drawn in it (`onDrawn`).
 * It may hear so more than once. For the root of the screens alone, after `useAppearance`, whose
 * effect draws before these run.
 */
export function useLookInApp(app: PhoneApp | undefined, onDrawn: () => void) {
    const settings = useStore((state) => state.settings);
    const customLayout = useStore((state) => state.customLayout);
    const layoutRead = useStore((state) => state.layoutRead);
    const stylesheet = useStore((state) => state.stylesheet);
    const kept = useStore((state) => state.look);
    useEffect(() => {
        const held = { settings, customLayout, layoutRead, stylesheet, look: kept };
        const text = app === undefined ? null : textToKeep(app, held);
        if (app === undefined || text === null) {
            return undefined;
        }
        const handOver = () => app.keepLook({ text, background: backgroundOf(document) });
        handOver();
        // The user's theme may be the phone's, which goes dark or light under the page.
        const dark = matchMedia("(prefers-color-scheme: dark)");
        dark.addEventListener("change", handOver);
        return () => dark.removeEventListener("change", handOver);
    }, [app, settings, customLayout, layoutRead, stylesheet, kept]);
    const waits = !useStore(lookIsKnown) && app?.offers("look") === true;
    useEffect(() => {
        if (!waits) {
            onDrawn();
            return undefined;
        }
        // Not ended with the screens: they are drawn anew as the host says what it serves, which
        // would begin the wait again.
        setTimeout(onDrawn, LONGEST_WAIT);
        return undefined;
    }, [waits, onDrawn]);
}
