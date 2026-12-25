import { createContext, type ReactNode, useContext, useEffect, useId, useRef } from "react";
import { createPortal } from "react-dom";
import { useClosedByBack } from "../back";
import { CloseIcon } from "../components/IconButton";
import { NeedsHost } from "../components/NeedsHost";
import { Covered, useCovering } from "../components/touch";
import { useFocusBack } from "./useFocusBack";

/** Where the phone screens draw their sheets, over everything else of theirs. */
export const SheetRoom = createContext<HTMLElement | null>(null);

interface Props {
    /** Its heading, which also names it to a screen reader. */
    title: string;
    /** Called by Back, its ×, a press beside it and Esc. */
    onClose(): void;
    /** Whether nothing in it needs the Mac, so that all of it can be pressed without. */
    local?: boolean;
    children: ReactNode;
}

/**
 * A sheet from the bottom of the phone screens: a menu, or a few choices, within a thumb's reach.
 * As high as what it holds, up to most of the screen, past which its body scrolls. A question that
 * waits for an answer, or anything the desktop shows too, is a `Dialog` instead.
 */
export function Sheet({ title, onClose, local = false, children }: Props) {
    const room = useContext(SheetRoom);
    const panel = useRef<HTMLElement>(null);
    const titleId = useId();
    useClosedByBack(onClose);
    useFocusBack();
    // Puts what lies under it out of reach.
    useCovering("sheet");
    useEffect(() => panel.current?.focus({ preventScroll: true }), []);
    if (room === null) {
        return null;
    }
    return createPortal(
        <div className="phone-sheet-room">
            {/* For a finger alone: the × says the same to everyone else. */}
            <div className="phone-scrim" aria-hidden="true" onClick={onClose} />
            <section
                ref={panel}
                className="phone-sheet"
                role="dialog"
                aria-modal="true"
                aria-labelledby={titleId}
                tabIndex={-1}
                onKeyDown={(event) => {
                    if (event.key === "Escape") {
                        onClose();
                    }
                }}
            >
                <header className="phone-sheet-head">
                    <h2 id={titleId}>{title}</h2>
                    <button
                        type="button"
                        className="phone-icon-button"
                        aria-label="Close"
                        onClick={onClose}
                    >
                        <svg viewBox="0 0 16 16" aria-hidden="true">
                            <CloseIcon />
                        </svg>
                    </button>
                </header>
                <div className="phone-sheet-body">
                    <Covered value={false}>
                        {local ? children : <NeedsHost>{children}</NeedsHost>}
                    </Covered>
                </div>
            </section>
        </div>,
        room,
    );
}
