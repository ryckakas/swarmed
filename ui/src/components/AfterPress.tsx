import { type ReactNode, useEffect, useState } from "react";
import { api } from "../api";
import type { ViewRule } from "../api/types";
import { inPhoneApp } from "../phoneApp";
import { useStore } from "../store";

// What stands in the place of a view or an app where this page cannot keep it off the network
// (`viewRule.ts`): that it cannot, and Show. Nothing of the view is handed over or loaded before.

/**
 * Whether what is remembered by `key` may load in this page, and what a press on its Show does. A
 * press counts for whatever goes by the same key until the page is loaded again, and for this very
 * view as long as it stands, whatever it is updated to.
 */
export function useMayShow(rule: ViewRule | null, key: string) {
    const allowApps = useStore((state) => state.allowApps);
    const kept = useStore((state) => state.appsAllowed.includes(key));
    const [stands, setStands] = useState(kept);
    useEffect(() => {
        if (kept) {
            setStands(true);
        }
    }, [kept]);
    return {
        may: rule === "held" || (rule === "after_press" && (kept || stands)),
        press: () => allowApps(key),
    };
}

/**
 * What it is that cannot keep a view in here, where one is not kept in, and until when a yes holds,
 * be it kept in or not. Both go by where the page is: in the app's own window, in the phone app, or
 * in a browser. In the phone app nobody knows of a page, and what draws it has a name of its own,
 * which the user updates it by. The page can load itself anew there with the app still open, and a yes
 * is over then too.
 */
export function here(): { cannot: string; until: string } {
    if (api.remote === undefined) {
        return { cannot: "This version of macOS cannot", until: "until Swarmed quits" };
    }
    return inPhoneApp()
        ? {
              cannot: "Android System WebView on this phone cannot",
              until: "until the phone app is started again at the latest",
          }
        : { cannot: "This browser cannot", until: "until this page is loaded again" };
}

/** What is said of `what` where it cannot be kept in. */
export function notKeptIn(what: string): string {
    return `${here().cannot} keep ${what} off the network: one that wants to can send out what is in it.`;
}

/**
 * Says why `what` waits, in the room it starts with, `height` pixels high; `null` where the
 * stylesheet says how high that is, on the phone screens.
 */
export function AfterPress(props: {
    what: string;
    height: number | null;
    onShow: () => void;
    children?: ReactNode;
}) {
    const { what, height, onShow, children } = props;
    return (
        <div className="after-press" style={height === null ? undefined : { minHeight: height }}>
            <p>{notKeptIn(what)}</p>
            {children}
            <button type="button" className="changes-refresh" onClick={onShow}>
                Show
            </button>
        </div>
    );
}
