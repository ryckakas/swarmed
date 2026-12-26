import { createContext, type ReactNode, useContext } from "react";
import { useStore } from "../store";
import { useTouch } from "./touch";

/**
 * Whether the phone screens say that the Mac cannot be reached (`phone/LinkLine.tsx`): a moment
 * after the link is down, so that one looked at as the phone is taken out flashes no words.
 */
export const HostAway = createContext(false);

/**
 * Whether what stands in it is still what was read before the link to the Mac was last lost, as a
 * request can be for a moment (`Request`): what needs the Mac in it is off, though the link is up.
 */
export const HostUnread = createContext(false);

/** Whether what needs the Mac is off here, which in the desktop's window it never is. */
export function useHostOff(): boolean {
    const touch = useTouch();
    const unread = useContext(HostUnread);
    const up = useStore((state) => state.link.up);
    return touch && (unread || !up);
}

/**
 * Turns off every control in it that is pressed for the Mac to do something, at once as the link to
 * it is down, on the phone screens alone: there it is lost all the time, and a press must not end in
 * silence. The desktop's window has none round what it holds. In the page it is nothing but the
 * switch, and what it holds is laid out as without it.
 *
 * It turns off the ways out too: a dialog opened from inside is to be drawn outside it, or to have
 * its own round no more than what needs the Mac. A `Sheet` does the second by itself.
 *
 * Nor does a field to type in belong inside: turned off, it loses the on-screen keyboard, and all
 * of the screen moves with that. What sends it does, and Enter in it asks `useHostOff`.
 */
export function NeedsHost({ children }: { children: ReactNode }) {
    const touch = useTouch();
    const off = useHostOff();
    if (!touch) {
        return children;
    }
    return (
        <fieldset className="needs-host" disabled={off}>
            {children}
        </fieldset>
    );
}

/** Why what needs the Mac is off, where nothing says more exactly what that is. */
export const WHEN_REACHED = "You can do this when the Mac can be reached.";

/** Says, while the Mac cannot be reached, why what stands under it is off. */
export function WhyOff({ className, children }: { className: string; children: ReactNode }) {
    return useContext(HostAway) ? <p className={className}>{children}</p> : null;
}
