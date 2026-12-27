import type { ReactNode } from "react";
import { Skeleton } from "../components/Skeleton";
import { inPhoneApp, useAppHost } from "../phoneApp";
import { useStore } from "../store";

// The phone screens before their first listing, inside the phone app. A link from there can take a
// while to come, or not come at all, and the app shows the page from its start. So the screens stand
// in their places from then on, the head of the tab chosen and the bar of tabs, and only what is
// between them waits. A browser draws its screens once it has a listing.

/** How many rows stand in for those to come: enough for a phone held upright. */
const ROWS = 8;

/** Whether the screens stand without a listing so far. Never in a browser. */
export function useOpening(): boolean {
    const read = useStore((state) => state.load === "ready");
    return inPhoneApp() && !read;
}

/**
 * What stands under the head of a tab, once the sessions are read: `children` are not even drawn
 * before that, so what they read or keep of the listing starts with the first one.
 */
export function OnceRead({ children }: { children: ReactNode }) {
    return useOpening() ? <Opening /> : children;
}

/** Whom the page waits for, over the room of what is to come. Why it waits, `LinkLine` says. */
function Opening() {
    const host = useAppHost();
    return (
        <div className="phone-scroll">
            <p className="phone-opening" role="status">
                {host === null ? "Connecting…" : `Connecting to ${host.name}…`}
            </p>
            <div aria-busy="true">
                {Array.from({ length: ROWS }, (_, at) => (
                    // biome-ignore lint/suspicious/noArrayIndexKey: the rows are alike and never move.
                    <div key={at} className="phone-row phone-session" aria-hidden="true">
                        <span className="phone-row-mark" />
                        <span className="phone-row-text">
                            <span className="phone-row-title">
                                <Skeleton width={`${72 - ((at * 17) % 35)}%`} />
                            </span>
                            <span className="phone-row-note">
                                <Skeleton width={`${48 - ((at * 11) % 20)}%`} />
                            </span>
                        </span>
                    </div>
                ))}
            </div>
        </div>
    );
}
