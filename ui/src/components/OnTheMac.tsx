import { api } from "../api";
import { inPhoneApp } from "../phoneApp";
import { inertProps, leftToMac, shellsServed } from "../remoteAccess";
import { useTouch } from "./touch";

/** Whether this window is in a browser elsewhere, reaching the Mac over the network. */
export function remoteWindow(): boolean {
    return api.remote !== undefined;
}

/** Whether this window leaves what needs `command` to the Mac: one elsewhere that is not served it. */
export function onMacOnly(command: string): boolean {
    return leftToMac(api.remote, command);
}

/**
 * Whether this window shows terminals and Claude Code's screens: the Mac's own windows always,
 * one elsewhere while the Mac serves them (`remote_shell`). Otherwise the server sends a window
 * elsewhere none of what a screen holds.
 */
export function shellsShown(): boolean {
    return shellsServed(api.remote);
}

/**
 * Where to find what the phone screens never show and `command` opens, such as a terminal, to say
 * it in a line in its place: the full window, for what the Mac serves this browser, else Swarmed
 * on the Mac, as always inside the phone app, which has no full window. `null` in every other
 * window, which shows it, or an inert control (`macOnly`).
 */
export function useElsewhere(command: string): string | null {
    const touch = useTouch();
    if (!touch) {
        return null;
    }
    return onMacOnly(command) || inPhoneApp() ? "Swarmed on the Mac" : "the full window";
}

/**
 * What leaves a control that needs `command` inert in a window elsewhere that is not served it:
 * disabled, never hidden, saying under the pointer that it is on the Mac. Spread after the
 * control's own `disabled` and `title`; nothing in the app's own windows. Marked too, so that a
 * finger, which points at nothing, is told in the control's own words (`touch.css`).
 */
export function macOnly(command: string): {
    disabled?: true;
    title?: string;
    "data-mac-only"?: true;
} {
    const inert = inertProps(api.remote, command);
    return inert.disabled ? { ...inert, "data-mac-only": true } : inert;
}

/**
 * Stands in, in a window elsewhere, for what only Swarmed on the Mac shows (a terminal, the
 * task's browser, a Claude Code screen, or a view or an image, while the Mac does not serve
 * it), saying so in its place. `className` gives it the room of what it stands for, so nothing around it moves.
 */
export function OnTheMac({ said, className }: { said: string; className?: string }) {
    return (
        <div className={className === undefined ? "on-the-mac" : `on-the-mac ${className}`}>
            <svg className="on-the-mac-icon" viewBox="0 0 16 16" aria-hidden="true">
                <rect x="2" y="2.5" width="12" height="8.5" rx="1" />
                <path d="M6 13.5h4M8 11v2.5" />
            </svg>
            <p>{said}</p>
        </div>
    );
}
