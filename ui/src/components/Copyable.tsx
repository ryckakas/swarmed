import {
    type ReactNode,
    type RefObject,
    useEffect,
    useLayoutEffect,
    useRef,
    useState,
} from "react";
import { barBeside } from "../codeText";
import { CopyIcon } from "./IconButton";

/** How long the button says what came of a press, in milliseconds. */
const SAID_FOR = 1500;

/** What came of the last press, and how a copy button says it. */
export const SAID = { copied: "Copied", refused: "Could not copy" } as const;

/** What came of the last press. */
export type Said = keyof typeof SAID;

interface Props {
    /** What a press puts on the clipboard. */
    text: string;
    /** A class of the block's own, beside `copyable`. */
    className?: string;
    children: ReactNode;
}

/**
 * A block with a button in its top right corner that copies `text`. The button floats over the
 * block, so that it never moves anything, and shows only while the pointer is over the block or
 * the keyboard is on the button.
 */
export function Copyable({ text, className, children }: Props) {
    const box = useRef<HTMLDivElement>(null);
    useClearOfBar(box);
    return (
        <div ref={box} className={className === undefined ? "copyable" : `copyable ${className}`}>
            {children}
            <CopyButton text={text} />
        </div>
    );
}

/**
 * Keeps the button clear of the block's scroll bar where scroll bars take room, as a long tool
 * call's body has one: its width is `--bar` on the box, which the button's corner is set in
 * by, and is measured again as the block is drawn wider, narrower or taller.
 */
function useClearOfBar(box: RefObject<HTMLDivElement | null>) {
    useLayoutEffect(() => {
        const shown = box.current;
        const block = shown?.firstElementChild;
        if (!(shown && block instanceof HTMLElement)) {
            return;
        }
        const look = () => {
            const style = getComputedStyle(block);
            const borders =
                Number.parseFloat(style.borderLeftWidth) +
                Number.parseFloat(style.borderRightWidth);
            const bar = barBeside(block.offsetWidth, block.clientWidth, borders);
            shown.style.setProperty("--bar", `${bar}px`);
        };
        look();
        const observer = new ResizeObserver(look);
        observer.observe(block);
        return () => observer.disconnect();
    }, [box]);
}

/** Puts `text` on the clipboard; a window with no clipboard refuses as one that says no. */
function write(text: string): Promise<void> {
    try {
        return navigator.clipboard.writeText(text);
    } catch (failed) {
        return Promise.reject(failed);
    }
}

/**
 * Copying `text` on a press, as every copy button does (a link's too, `links.ts`): `copy`
 * writes the clipboard and never reads it, and must be called in the press itself, since WebKit
 * lets a page write the clipboard only then; `said` is what came of it, for a moment.
 */
export function useCopy(text: string): { said: Said | null; copy(): void } {
    const [said, setSaid] = useState<Said | null>(null);
    const timer = useRef<number | undefined>(undefined);
    useEffect(() => () => window.clearTimeout(timer.current), []);
    const say = (now: Said) => {
        window.clearTimeout(timer.current);
        setSaid(now);
        timer.current = window.setTimeout(() => setSaid(null), SAID_FOR);
    };
    const copy = () => {
        write(text).then(
            () => say("copied"),
            () => say("refused"),
        );
    };
    return { said, copy };
}

/**
 * The button itself. It writes the clipboard when pressed and never reads it, then says for a
 * moment whether that worked. A press takes no focus and starts no selection, so it neither
 * lets go of words selected nor brings up the Quote button. Where it stands among other
 * buttons, as on a message, those decide when it shows.
 */
export function CopyButton(props: {
    text: string;
    label?: string;
    /** Standing in a row of buttons rather than floating over a block's corner. */
    inline?: boolean;
}) {
    const { text, label = "Copy", inline = false } = props;
    const { said, copy } = useCopy(text);
    return (
        <div
            className={inline ? "copy-corner copy-inline" : "copy-corner"}
            data-said={said ?? undefined}
        >
            <output className="copy-said">{said && SAID[said]}</output>
            <button
                type="button"
                className="copy-button"
                aria-label={label}
                title={label}
                onMouseDown={(event) => event.preventDefault()}
                onClick={copy}
            >
                <svg viewBox="0 0 16 16" aria-hidden="true">
                    <CopyIcon />
                </svg>
            </button>
        </div>
    );
}
