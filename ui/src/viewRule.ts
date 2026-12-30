import { useSyncExternalStore } from "react";
import { api } from "./api";
import { LinkError } from "./api/client";
import type { PageFound, ViewRule, WindowFound } from "./api/types";
import { loadedFrom } from "./htmlview";
import { leftToMac } from "./remoteAccess";

// Which rule this page shows agents' views and MCP apps by: whether they are kept off the network
// here, and so show by themselves, or wait for a press each. The core decides it (`views/rule.rs`),
// for every page alike. This one finds out what the core asks for, and draws what it is told.
//
// - In the app's own window that is a look at itself. The app turns two features of WebKit's off
//   there (`crates/webkit`), in the page as in its frames, so the page sees for both whether they are.
// - What the core asks a page elsewhere for is what the check says there: a document of Swarmed's
//   own, loaded in a frame out of sight, that finds out whether this browser heeds what every view is
//   sent with. It comes by the door that views come by, so it says what holds for them.
// - Only what comes from the check's own frame counts, and only the first of it. Else a view could
//   answer in its place.
// - It is asked once for each load of the page, as soon as there is anything to ask and before any
//   view is there (`RemoteGate`). A check that has spoken is not run again: what it said goes to the
//   core once the link is back, if that was down. One that was silent while the link went down is.
//   So is one that never came into its frame, once more: that says nothing of the browser.
// - Whatever goes wrong otherwise comes out as a press for each. Only the core says that none is
//   needed.

/**
 * How long the check has to say its word once it has loaded, in milliseconds. It gives up by itself
 * after 2 seconds, and the slowest browser took less than one.
 */
export const CHECK_WITHIN = 3000;

/**
 * How long it has to load, in milliseconds. A slow link says nothing of what the browser keeps in,
 * and one taken for a no costs a press for every view for as long as the page is there.
 */
export const LOADED_WITHIN = 10_000;

/** How long after a call failed for want of the link that is looked at, in milliseconds. */
export const LOOK_AGAIN = 1000;

let rule: ViewRule | null = null;
let learning: Promise<void> | null = null;
const listeners = new Set<() => void>();

/** In the place of the check's word: that its document did not come, by the phone app's word. */
const NEVER_CAME = Symbol("the check did not come into its frame");

/**
 * Loads the check from an address, and gives what it says; `undefined` where it says nothing, and
 * `NEVER_CAME`.
 */
type Check = (address: string) => Promise<unknown>;

/**
 * Finds out which rule this page goes by, unless it is known. Asked again it finds out again only
 * where there was nowhere to load a view from, which can change with what the Mac serves, or where
 * pairing was lost before it was known.
 */
export function learnViewRule(check: Check = wordOfCheck): Promise<void> {
    if (rule === "held" || rule === "after_press") {
        return Promise.resolve();
    }
    learning ??= learnt(check)
        .then((told) => {
            if (told !== null) {
                rule = told;
                for (const listener of listeners) {
                    listener();
                }
            }
        })
        .finally(() => {
            // Also where it came to nothing, or no view would show for as long as the page is there.
            learning = null;
        });
    return learning;
}

/** What the core says; `null` where this page is not paired any more, and has nobody to ask. */
async function learnt(check: Check): Promise<ViewRule | null> {
    const heard: Heard = {};
    for (;;) {
        try {
            return await askedThrough(check, heard);
        } catch (error) {
            if (!(error instanceof LinkError)) {
                return api.remote?.paired() === false ? null : "after_press";
            }
            await linkBack();
        }
    }
}

/** What came of the check so far. */
interface Heard {
    /** What it said, once it has said anything. */
    word?: unknown;
    /** Whether one did not come. */
    missed?: boolean;
}

/** Asks the core for the rule, and has the check speak first where the core asks for that. */
async function askedThrough(check: Check, heard: Heard): Promise<ViewRule> {
    await api.remote?.connect();
    const { word } = heard;
    let told = await api.viewRule(word === undefined ? atFirst() : { checked: word });
    if ("check" in told) {
        heard.word = await checkedBy(check, told.check, heard);
        told = await api.viewRule({ checked: heard.word ?? null });
    }
    return "rule" in told ? told.rule : "after_press";
}

/** What the check at `address` says. The first that did not come is like a call that failed. */
async function checkedBy(check: Check, address: string, heard: Heard): Promise<unknown> {
    const word = await check(address);
    if (word !== NEVER_CAME) {
        return word;
    }
    if (heard.missed) {
        return undefined;
    }
    heard.missed = true;
    throw new LinkError();
}

/** What this page finds out before it is asked for anything. */
function atFirst(): PageFound | WindowFound {
    return api.remote === undefined ? lookOfWindow() : placeFound();
}

/** Which of the features are off in this window that the app turns off. */
function lookOfWindow(): WindowFound {
    return {
        peerConnectionsOff: typeof RTCPeerConnection === "undefined",
        preconnectOff: document.createElement("link").relList.supports("preconnect") === false,
    };
}

/** Whether this page has anywhere to load a view from. */
function placeFound(): PageFound {
    const brought = api.remote?.app?.offers("views") ?? true;
    return brought && !leftToMac(api.remote, "view_put") ? "somewhere" : "nowhere";
}

/** Resolves once the link is up: looked at after a moment, as a call can fail before it is down. */
async function linkBack(): Promise<void> {
    await new Promise((done) => setTimeout(done, LOOK_AGAIN));
    const { remote } = api;
    if (remote === undefined || remote.standing().up) {
        return;
    }
    await new Promise<void>((goOn) => {
        const stop = remote.onStanding(() => {
            if (remote.standing().up) {
                stop();
                goOn();
            }
        });
    });
}

/** Loads the check at `address` in a frame out of sight for as long as it takes, and hears it. */
function wordOfCheck(address: string): Promise<unknown> {
    const frame = document.createElement("iframe");
    frame.setAttribute("sandbox", "allow-scripts");
    frame.setAttribute("aria-hidden", "true");
    frame.referrerPolicy = "no-referrer";
    frame.tabIndex = -1;
    frame.className = "view-check";
    frame.src = address;
    return new Promise((done) => {
        const over = (word?: unknown) => {
            clearTimeout(limit);
            window.removeEventListener("message", hear);
            unheard?.();
            frame.remove();
            done(word);
        };
        const hear = ({ source, data }: MessageEvent) => {
            if (source !== null && source === frame.contentWindow) {
                over(data);
            }
        };
        let limit = setTimeout(over, LOADED_WITHIN);
        const loaded = () => {
            clearTimeout(limit);
            limit = setTimeout(over, CHECK_WITHIN);
        };
        frame.addEventListener("load", loaded, { once: true });
        window.addEventListener("message", hear);
        const unheard = api.remote?.app?.onViewFailed((view) => {
            if (loadedFrom(address, view)) {
                over(NEVER_CAME);
            }
        });
        document.body.append(frame);
    });
}

/** The rule this page goes by; `null` while it is not known yet. */
export function useViewRule(): ViewRule | null {
    return useSyncExternalStore(onRule, ruleNow, ruleNow);
}

function ruleNow(): ViewRule | null {
    return rule;
}

function onRule(listener: () => void): () => void {
    listeners.add(listener);
    return () => listeners.delete(listener);
}

/**
 * The key a press to show a view is remembered by, beside those of apps (`consentKey`): the view's
 * HTML, whole, so that no other view goes by it. An app's begins with a bracket, and so is never
 * the same.
 */
export function viewKey(html: string): string {
    return `view:${html}`;
}
