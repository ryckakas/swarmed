import { useCallback, useEffect, useState } from "react";
import type { LinkStanding } from "../api/client";
import { clockTime } from "../rateLimit";
import { useStore } from "../store";
import { onceSeenFor, useBackInView } from "./useBackInView";

// When the line about the link to the Mac is there, and what it says (`LinkLine.tsx`).
//
// It comes once the link has been down for a moment while someone looked, as most losses are over
// before anyone could read of them. A phone that was put away has mostly lost its link as it is
// taken out again, and has it back in less: so nobody finds a line there that they did not see
// come, and nothing moves as they aim. One they did see stays while the phone is away, with its
// room, for the same reason.
//
// Its words go by themselves once the Mac answers. Its room does not: what is under it would move up
// just as Allow can be pressed again. That goes with the screen it stands on, or as the phone is
// taken out again after the Mac answered.

/** How long the link is down before that is said, with the page in view all the while. */
export const SAID_AFTER = 1500;

type Down = LinkStanding & { up: false };

export interface Line {
    /** That the Mac is out of reach, that it is back, or nothing, which takes no room. */
    says: "nothing" | "away" | "back";
    /** How the link stood when it was last down. */
    last: Down | null;
    /** The screen on which the Mac came back. */
    screen: string;
}

export const NO_LINE: Line = { says: "nothing", last: null, screen: "" };

/** What the line says once the link stands as `link` says, on `screen`. */
export function lineAfter(line: Line, link: LinkStanding, screen: string): Line {
    if (line.says === "away") {
        if (link.up) {
            return { ...line, says: "back", screen };
        }
        const { last } = line;
        return last?.kind === link.kind && last.since === link.since
            ? line
            : { ...line, last: link };
    }
    return line.says === "back" && line.screen !== screen ? NO_LINE : line;
}

/** The line, once the link has been down for a while as `link` says; as it was if it is up. */
export function lineOnceDown(line: Line, link: LinkStanding): Line {
    return link.up ? line : { ...line, says: "away", last: link };
}

/** The line as the phone screens show it now. */
export function useLinkLine(): Line {
    const link = useStore((state) => state.link);
    const screen = useStore((state) => `${state.phoneTab} ${state.selectedSessionId}`);
    const [before, setLine] = useState(NO_LINE);
    // Settled as it is drawn, not after: no words that are no longer true are on screen for a frame.
    const line = lineAfter(before, link, screen);
    if (line !== before) {
        setLine(line);
    }
    const unsaid = !link.up && line.says !== "away";
    useEffect(() => {
        if (!unsaid) {
            return;
        }
        return onceSeenFor(SAID_AFTER, () =>
            setLine((now) => lineOnceDown(now, useStore.getState().link)),
        );
    }, [unsaid]);
    useBackInView(useCallback(() => setLine((now) => (now.says === "back" ? NO_LINE : now)), []));
    return line;
}

/** Why the Mac cannot be reached. A cause this does not know is one more way of not answering. */
export function awaySaid({ kind, since }: Down, now: Date): string {
    switch (kind) {
        case "connecting":
            return "Connecting to the Mac.";
        case "offline":
            return "The phone is offline.";
        case "no-relay":
            return "The phone reaches no relay.";
        case "app-too-old":
            return "This app is too old for the relay. Update it.";
        case "stopped":
            return "The app has stopped connecting.";
        default:
            return `No answer from the Mac since ${clockTime(since / 1000, now)}.`;
    }
}
