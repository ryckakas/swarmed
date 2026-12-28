import type { ReactNode } from "react";
import type { AskedAddress } from "../askedAddress";
import { ASKED_BAR } from "../scrollSpot";
import { SafePresses } from "./SafePresses";

interface Props {
    /** What moves it or changes what it asks, in words: see `SafePresses`. */
    moved: string;
    /** The button that says yes. */
    yes: ReactNode;
    onDismiss: () => void;
    children: ReactNode;
}

/**
 * What a view or an app asks the user, over its frame, with the yes and the no. The view or the app
 * chooses when it comes up, and so could have it come under a press that was meant for something
 * else: it takes none in its first moment (`SafePresses`), by a pointer or a key as little as by a
 * finger. Nor does it just after it was moved on the screen, which a view can do as well: by growing
 * in a conversation that holds to its end, or by scrolling from inside its frame. What the agent
 * writes meanwhile does not move it: a conversation pauses at its row for it (`useScrollSpot.ts`).
 */
export function AskedBar({ moved, yes, onDismiss, children }: Props) {
    return (
        <SafePresses moved={moved} roams>
            <div className={`html-view-note ${ASKED_BAR}`}>
                {children}
                <span className="html-view-choices">
                    {yes}
                    <button type="button" className="changes-refresh" onClick={onDismiss}>
                        Dismiss
                    </button>
                </span>
            </div>
        </SafePresses>
    );
}

/**
 * Asks whether to open `to`, which a view or an app (`by`) wants opened. Whose address it is stands
 * by itself, and only the whole of it scrolls, in a box below: so the host is in sight however long
 * the rest is, and whatever stands before it (`askedAddress.ts`).
 */
export function LinkAsked(props: {
    by: "view" | "app";
    to: AskedAddress;
    moved: string;
    /** Told whether it is to be opened. */
    onAnswer: (open: boolean) => void;
}) {
    const { by, to, moved, onAnswer } = props;
    const open = (
        <button type="button" className="changes-refresh" onClick={() => onAnswer(true)}>
            Open
        </button>
    );
    return (
        <AskedBar moved={`${moved} ${to.whole}`} yes={open} onDismiss={() => onAnswer(false)}>
            <div className="html-view-to">
                <p>
                    This {by} asks to open {to.host !== "" && <strong>{to.host}</strong>}
                </p>
                <code className="html-view-address">{to.whole}</code>
            </div>
        </AskedBar>
    );
}
