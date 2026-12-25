import { createContext, useContext, useState } from "react";
import { PanelIcon } from "../components/IconButton";
import { useStore } from "../store";
import { Sheet } from "./Sheet";

/** Whether there is a full window to go to: not where the phone screens are all there is. */
export const FullWindowOffered = createContext(true);

/**
 * The three dots at the end of a screen's head, and the sheet they open: what is for the whole app.
 * The way to the full window is all it holds so far, so without that there are no dots.
 */
export function Menu() {
    const offered = useContext(FullWindowOffered);
    const [open, setOpen] = useState(false);
    const showFullWindow = useStore((state) => state.showFullWindow);
    if (!offered) {
        return null;
    }
    return (
        <>
            <button
                type="button"
                className="phone-icon-button"
                aria-label="Menu"
                aria-haspopup="dialog"
                onClick={() => setOpen(true)}
            >
                <svg viewBox="0 0 16 16" aria-hidden="true">
                    <path d="M8 3.2v.1M8 7.95v.1M8 12.7v.1" strokeWidth="2.4" />
                </svg>
            </button>
            {open && (
                <Sheet title="Menu" onClose={() => setOpen(false)} local={true}>
                    <button
                        type="button"
                        className="phone-sheet-row"
                        onClick={() => showFullWindow(true)}
                    >
                        <svg viewBox="0 0 16 16" aria-hidden="true">
                            <PanelIcon />
                        </svg>
                        <span className="phone-row-text">
                            <span>Open the full window</span>
                            <span className="phone-row-note">
                                Swarmed as on the Mac, made for a wide screen. Phone screens, at the
                                foot of its sidebar, leads back here.
                            </span>
                        </span>
                    </button>
                </Sheet>
            )}
        </>
    );
}
