import { createContext, type ReactNode, useContext } from "react";
import { useStore } from "../store";
import { useTouch } from "./touch";

/**
 * Whether the phone screens say that the Mac cannot be reached (`phone/LinkLine.tsx`): a moment
 * after the link is down, so that one looked at as the phone is taken out flashes no words.
 */
export const HostAway = createContext(false);

interface Props {
    /** Whether it is off for a reason of its own too. */
    off?: boolean;
    children: ReactNode;
}

/**
 * Turns off every control in it that is pressed for the Mac to do something, at once as the link to
 * it is down, on the phone screens alone: there it is lost all the time, and a press must not end in
 * silence. The desktop's window has none round what it holds. In the page it is nothing but the
 * switch, and what it holds is laid out as without it.
 *
 * It turns off the ways out too: a dialog opened from inside is to be drawn outside it, or to have
 * its own round no more than what needs the Mac. A `Sheet` does the second by itself.
 */
export function NeedsHost({ off = false, children }: Props) {
    const touch = useTouch();
    const up = useStore((state) => state.link.up);
    if (!touch) {
        return children;
    }
    return (
        <fieldset className="needs-host" disabled={off || !up}>
            {children}
        </fieldset>
    );
}

/** Says, while the Mac cannot be reached, why what stands under it is off. */
export function WhyOff({ className, children }: { className: string; children: ReactNode }) {
    return useContext(HostAway) ? <p className={className}>{children}</p> : null;
}
