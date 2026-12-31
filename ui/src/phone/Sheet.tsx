import { createContext, type ReactNode, useContext, useEffect, useId, useRef } from "react";
import { createPortal } from "react-dom";
import { useClosedByBack } from "../back";
import { CloseIcon } from "../components/IconButton";
import { HostAway, NeedsHost, useHostOff, WHEN_REACHED } from "../components/NeedsHost";
import { onMacOnly } from "../components/OnTheMac";
import { SafePresses } from "../components/SafePresses";
import { Covered, useCovering } from "../components/touch";
import { ON_THE_MAC_TITLE } from "../remoteAccess";
import { useFocusBack } from "./useFocusBack";

/** Where the phone screens draw their sheets, over everything else of theirs. */
export const SheetRoom = createContext<HTMLElement | null>(null);

interface Props {
    /** Its heading, which also names it to a screen reader. */
    title: string;
    /** Called by Back, its ×, a press beside it and Esc. */
    onClose(): void;
    /**
     * Whether it is not off as a whole while the Mac cannot be reached: nothing in it needs the Mac,
     * or it has a field to type in, and `NeedsHost` round its buttons itself.
     */
    local?: boolean;
    /**
     * Which of the things it shows one after the other is up, where a choice in it leads to more: it
     * is one sheet all along, so that Back, the × and a press beside it close all of it.
     */
    view?: string;
    /** What it is about, on a line under its heading, where it says why it is off as well. */
    about?: string;
    /** What went wrong, over what can be pressed, where scrolling cannot hide it. */
    problem?: string | null;
    /** What it holds in words, where that can change while it is open: see `SafePresses`. */
    moved?: string;
    children: ReactNode;
}

/**
 * A sheet from the bottom of the phone screens: a menu, or a few choices, within a thumb's reach.
 * As high as what it holds, up to most of the screen, past which its body scrolls. A question that
 * waits for an answer, or anything the desktop shows too, is a `Dialog` instead.
 *
 * It ends at the foot of the screen, so what comes over its choices moves none of them. It takes no
 * press in its first moment, nor in that of each `view`, as it comes up under a finger.
 */
export function Sheet(props: Props) {
    const { title, onClose, local = false, view = "", problem = null, moved = "" } = props;
    const room = useContext(SheetRoom);
    const panel = useRef<HTMLElement>(null);
    const titleId = useId();
    useClosedByBack(onClose, true);
    useFocusBack();
    // Puts what lies under it out of reach.
    useCovering("sheet", view);
    const off = useHostOff() && !local;
    // biome-ignore lint/correctness/useExhaustiveDependencies: what had the focus goes with its view
    useEffect(() => {
        // A field in it may have taken the focus as it was drawn.
        if (!panel.current?.contains(document.activeElement)) {
            panel.current?.focus({ preventScroll: true });
        }
    }, [view]);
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
                {props.about !== undefined && <About said={props.about} />}
                {problem !== null && (
                    <p className="phone-sheet-problem" role="alert">
                        {problem}
                    </p>
                )}
                <div key={view} className="phone-sheet-body">
                    <Covered value={false}>
                        <SafePresses off={off} moved={`${moved} ${problem}`}>
                            {local ? props.children : <NeedsHost>{props.children}</NeedsHost>}
                        </SafePresses>
                    </Covered>
                </div>
            </section>
        </div>,
        room,
    );
}

/** What a sheet is about, or in the same place why most of it is off. */
function About({ said }: { said: string }) {
    const away = useContext(HostAway);
    return (
        <p className="phone-sheet-about" data-off={away}>
            {away ? WHEN_REACHED : said}
        </p>
    );
}

export interface SheetRowProps {
    /** The paths of a 16 by 16 drawing. */
    icon?: ReactNode;
    /** A whole drawing in the icon's place, for one that is no such paths. */
    mark?: ReactNode;
    label: string;
    /** What it does, where its label does not say it all. */
    note?: string;
    /** Why it is off, said in place of the note; `null` while it is not. */
    off?: string | null;
    /** The command it needs of the Mac, if any: off where the Mac does not serve it here. */
    command?: string;
    /** Whether something else in the sheet is under way, which says so itself. */
    busy?: boolean;
    /** Whether it is the one chosen, of several of which one is; left out for any other row. */
    chosen?: boolean;
    onPress(): void;
}

/** One choice of a sheet: its icon, what it is called and, in words, what it does or why it is off. */
export function SheetRow(props: SheetRowProps) {
    const { icon, mark, label, note, off = null, command, busy = false, chosen, onPress } = props;
    const elsewhere = command !== undefined && onMacOnly(command) ? ON_THE_MAC_TITLE : null;
    const why = elsewhere ?? off;
    const said = why ?? note;
    return (
        <button
            type="button"
            className="phone-sheet-row"
            aria-pressed={chosen}
            disabled={busy || why !== null}
            onClick={onPress}
        >
            {icon !== undefined && (
                <svg viewBox="0 0 16 16" aria-hidden="true">
                    {icon}
                </svg>
            )}
            {mark}
            <span className="phone-row-text">
                <span>{label}</span>
                {said !== undefined && <span className="phone-row-note">{said}</span>}
            </span>
            {chosen === true && (
                <svg className="phone-chosen" viewBox="0 0 16 16" aria-hidden="true">
                    <path d="M3 8.5 6.5 12 13 4.5" />
                </svg>
            )}
        </button>
    );
}
