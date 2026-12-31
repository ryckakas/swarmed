import { useEffect } from "react";
import { api } from "../api";
import type { PhoneApp } from "../api/client";
import type { Layers } from "../back";
import { inbox } from "../inbox";
import { CONVERSATION_SHOWN, useStore } from "../store";
import { findSession } from "../tree";
import { onScreen } from "../windows";
import { TABS, tabShown } from "./tabs";

// What the phone screens do for the notices of the phone app around them (`PhoneApp.waiting`,
// `PhoneApp.onOpen`). The host sends the app those while it is closed or locked; the page never
// adds one.
//
// - Which sessions still wait is said by what was read over the link there is, and by nothing older:
//   the app takes away the notices of all others, and one that came meanwhile must not go for what the
//   page knew before. So nothing is said while the link is down, and all of it again after each new
//   one, though it may be the same: the app counts a list only for the link it was said over.
// - A notice that was pressed leads to its session's conversation, with home under it. Where the page
//   knows the session it does so at once, also without a link: what was read of it before is there,
//   and the rest comes as the link does. The host tells a phone of a session that the page may not
//   have heard of yet. Then the sessions are read again first, as soon as there is a link.
// - That can take minutes. If the user went on to something else by then, or typed anything where they
//   are, a message or a search, nothing comes up under their fingers: they find the session on the
//   Waiting tab, as any other. A conversation that went from the screen by itself, closed on the Mac, is
//   no such move of theirs.

type State = ReturnType<typeof useStore.getState>;

/** What of the store says which sessions wait, and whether that was read over this very link. */
const FROM = ["projects", "snoozeNow", "panes", "windowed", "load", "link"] as const;

/** Whether the sessions were read over the link there is (`linkShown.ts`), or over the first. */
function isRead({ link, load }: State): boolean {
    return link.up && load === "ready";
}

/** The sessions that wait for the user and are not on the screen, as the full window counts them. */
function waitingNow({ projects, snoozeNow, panes, windowed }: State): number[] {
    const seen = onScreen(panes, windowed);
    return inbox(projects, snoozeNow)
        .map(({ session }) => session.id)
        .filter((id) => !seen.includes(id))
        .sort((one, other) => one - other);
}

/** Tells `app` which sessions wait, as that changes, until what this returns is called. */
export function saysWaiting(app: Pick<PhoneApp, "waiting">): () => void {
    /** What was said over the link there is, in words that tell two lists apart. */
    let said: string | null = null;
    const say = (state: State) => {
        const waiting = isRead(state) ? waitingNow(state) : null;
        const now = waiting === null ? null : waiting.join();
        if (waiting !== null && now !== said) {
            app.waiting(waiting);
        }
        said = now;
    };
    say(useStore.getState());
    return useStore.subscribe((state, before) => {
        if (FROM.some((field) => state[field] !== before[field])) {
            say(state);
        }
    });
}

/** Where the user is on the page: the open conversation, what shows of it, and what is around it. */
function whereabouts(layers: Layers) {
    const { phoneTab, selectedSessionId, phoneShows } = useStore.getState();
    const { tab, file, view } = phoneShows[selectedSessionId ?? 0] ?? CONVERSATION_SHOWN;
    return {
        session: selectedSessionId,
        within: [tab, file, view],
        around: [tabShown(phoneTab), layers.everOver],
    };
}

type Whereabouts = ReturnType<typeof whereabouts>;

/** Whether the user went from `from` to somewhere else by now. */
function isElsewhere(from: Whereabouts, now: Whereabouts): boolean {
    if (from.around.some((one, at) => one !== now.around[at])) {
        return true;
    }
    const { projects } = useStore.getState();
    const wentByItself = now.session === null && !findSession(projects, from.session);
    return !(wentByItself || isSameWithin(from, now));
}

function isSameWithin(from: Whereabouts, now: Whereabouts): boolean {
    return from.session === now.session && from.within.every((one, at) => one === now.within[at]);
}

/** Ends the wait for the session of the notice pressed last, if there is one. */
let giveUp: () => void = () => undefined;

/**
 * Shows the session `sessionId`, whose notice was pressed, once the page knows it. It is not given up
 * as the screens go, since they are drawn anew where the host serves something else than before.
 */
export function noticePressed(sessionId: number, layers: Layers) {
    giveUp();
    const from = whereabouts(layers);
    // The next time that the sessions are read over a link they are read anew, if there is none now.
    let isAnew = !isRead(useStore.getState());
    const over = new AbortController();
    const { signal } = over;
    const look = () => {
        if (signal.aborted) {
            return;
        }
        const state = useStore.getState();
        const isKnown = findSession(state.projects, sessionId) !== undefined;
        if (isElsewhere(from, whereabouts(layers))) {
            giveUp();
        } else if (isKnown || (isAnew && isRead(state))) {
            giveUp();
            showSession(sessionId, layers);
        }
    };
    signal.addEventListener("abort", useStore.subscribe(look));
    giveUp = () => over.abort();
    // Before any box hears of it, whatever that does with what is typed.
    document.addEventListener("input", giveUp, { capture: true, signal });
    look();
    if (!(signal.aborted || isAnew)) {
        void useStore
            .getState()
            .refresh(api)
            .then(() => {
                isAnew = true;
                look();
            });
    }
}

/**
 * Shows the conversation of session `sessionId`, or home where there is no such session. Its changes, a
 * file or a view of it that it was left with make way: what it waits with is in what was said.
 */
export function showSession(sessionId: number, layers: Layers) {
    const { projects, open, report, showOnPhone, showPhoneTab, startNew } = useStore.getState();
    layers.uncover();
    showPhoneTab(TABS[0].id);
    if (findSession(projects, sessionId) === undefined) {
        startNew();
        return;
    }
    showOnPhone(sessionId, { tab: "talk", file: null, view: null });
    open(api, sessionId).catch(report);
}

/** Has the notices of `app` go by these screens, whose layers are `layers`. For their root alone. */
export function useNotices(app: PhoneApp | undefined, layers: Layers) {
    useEffect(() => {
        if (app === undefined) {
            return undefined;
        }
        const ends = [app.onOpen((session) => noticePressed(session, layers)), saysWaiting(app)];
        return () => {
            for (const end of ends) {
                end();
            }
        };
    }, [app, layers]);
}
