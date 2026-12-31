import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { useStore } from "../store";
import { NeedsHost } from "./NeedsHost";

// A view or an app whose document did not come: it could not be handed to the host, or what the host
// had of it did not reach the frame. Of the second only the phone app knows (`PhoneApp.onViewFailed`):
// anywhere else a frame has loaded, for all that a page can see, whatever is in it.
//
// It says so in the room it had, with Load again. By itself it is loaded again each time the link to
// the host is back, and at no other time: what fails with the link up could fail for good. Every try
// hands the document over anew, and the host gives it another id for that, so that a word about the
// try before cannot be taken for one about this.

/** The tries at loading a view or an app. */
interface Tries {
    /** Which one this is, from 0. */
    at: number;
    /** Whether it came to nothing. */
    failed: boolean;
    /** Says that there is something to wait for. */
    begun(): void;
    fail(): void;
    /** Makes the next one. */
    again(): void;
}

/** Counts the tries, and makes the next one as the link is back after one that failed. */
export function useTries(): Tries {
    const [{ at, failed }, setTries] = useState({ at: 0, failed: false });
    const up = useStore((state) => state.link.up);
    const wasAway = useRef(false);
    const failing = (now: boolean) =>
        setTries((tries) => (tries.failed === now ? tries : { ...tries, failed: now }));
    const again = () => setTries((tries) => ({ at: tries.at + 1, failed: false }));
    // biome-ignore lint/correctness/useExhaustiveDependencies: `again` is another with each drawing
    useEffect(() => {
        if (failed && up && wasAway.current) {
            again();
        }
        wasAway.current = failed && !up;
    }, [failed, up]);
    return { at, failed, begun: () => failing(false), fail: () => failing(true), again };
}

/** Calls `failed` with the id of each view or app whose document the phone app could not get. */
export function useViewFailed(failed: (view: string) => void) {
    const latest = useRef(failed);
    latest.current = failed;
    useEffect(() => api.remote?.app?.onViewFailed((view) => latest.current(view)), []);
}

function LoadAgain({ onPress }: { onPress: () => void }) {
    return (
        <NeedsHost>
            <button type="button" className="changes-refresh" onClick={onPress}>
                Load again
            </button>
        </NeedsHost>
    );
}

/**
 * In the place of `what`, which did not come, `height` pixels high; `null` where the stylesheet says
 * how high that is, on the phone screens.
 */
export function DidNotLoad(props: {
    what: "app" | "page" | "view";
    height: number | null;
    onAgain: () => void;
}) {
    const { what, height, onAgain } = props;
    return (
        <div
            className="view-not-loaded"
            role="status"
            style={height === null ? undefined : { minHeight: height }}
        >
            <p>{`This ${what} did not load.`}</p>
            <LoadAgain onPress={onAgain} />
        </div>
    );
}

/** Over a view whose newer document did not come. The one before it stays, with all done in it. */
export function NewerDidNotLoad({ onAgain }: { onAgain: () => void }) {
    return (
        <div className="html-view-note view-newer-not-loaded" role="status">
            <span>The newest version of this view did not load.</span>
            <LoadAgain onPress={onAgain} />
        </div>
    );
}
