import { api } from "../api";
import { inertProps, leftToMac } from "../remoteAccess";

/** Whether this window is in a browser elsewhere, reaching the Mac over the network. */
export function remoteWindow(): boolean {
    return api.remote !== undefined;
}

/** Whether this window leaves what needs `command` to the Mac: one elsewhere that is not served it. */
export function onMacOnly(command: string): boolean {
    return leftToMac(api.remote, command);
}

/**
 * What leaves a control that needs `command` inert in a window elsewhere that is not served it:
 * disabled, never hidden, saying under the pointer that it is on the Mac. Spread after the
 * control's own `disabled` and `title`; nothing in the app's own windows.
 */
export function macOnly(command: string): { disabled?: true; title?: string } {
    return inertProps(api.remote, command);
}

/**
 * Stands in, in a window elsewhere, for what only Swarmed on the Mac shows (a terminal, the
 * task's browser, a Claude Code screen, or a view or an image a Mac does not serve), saying so
 * in its place. `className` gives it the room of what it stands for, so nothing around it moves.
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
