import {
    type FocusEvent,
    type ReactNode,
    type RefObject,
    useId,
    useLayoutEffect,
    useRef,
} from "react";
import { useStore } from "../store";
import { useCutShort } from "../useCutShort";

interface Props {
    /** The transcript it is in, by `scrollKey`: a sub-agent's counts its own messages. */
    place: string;
    /** The message's item key in that transcript. */
    itemKey: number;
    /** What the message says, which is drawn as `children`: other words fold differently. */
    text: string;
    children: ReactNode;
}

/**
 * The words of a message posted into a conversation, the user's own or another session's,
 * folded to their first three lines as drawn until the user opens them: long instructions would
 * otherwise bury the work that follows. Three lines of the words' own line height (`3lh`), so
 * the fold follows the text size, and wrapped to the transcript's width, so one long line folds
 * as several do. Folded, its paragraphs, lists and quotes stand flush (`app.css`), so that the
 * three lines are three lines of words, not two and the space between them; opened, they are
 * spaced as written. What leaves something out fades on its last line and offers the rest, and
 * a message that fits shows as it is, with nothing under it.
 *
 * Every message starts folded. Whether one is open is kept in the store, per transcript and
 * message (`openMessages`), so opening one opens no other, and neither later events nor another
 * session opened meanwhile fold it again. Only presentation: what was sent, and what the
 * message offers (links, mentions, copying, its actions), stays as it was. Pressing the button
 * is the one way to open or fold it, but for the keyboard reaching a link in what is folded
 * away, which opens it, so that what has the keyboard is never out of sight. Folding a long one
 * from its button at the end brings it back into sight, rather than leaving the reader where
 * its end used to be.
 */
export function MessageFold({ place, itemKey, text, children }: Props) {
    const open = useStore((state) => state.openMessages[place]?.includes(itemKey) ?? false);
    const toggleMessage = useStore((state) => state.toggleMessage);
    return (
        <FoldedWords open={open} onToggle={() => toggleMessage(place, itemKey)} text={text}>
            {children}
        </FoldedWords>
    );
}

interface FoldedProps {
    /** Whether the message shows whole. */
    open: boolean;
    /** Opens it, or folds it again. */
    onToggle: () => void;
    text: string;
    children?: ReactNode;
}

/** A message's words, folded or open as `open` says, with the button that changes that. */
export function FoldedWords({ open, onToggle, text, children }: FoldedProps) {
    const body = useRef<HTMLDivElement>(null);
    const cut = useCutShort(body, text, !open);
    useBackInSight(body, open);
    const id = useId();
    const reveal = (event: FocusEvent<HTMLDivElement>) => {
        const shown = body.current;
        if (!open && shown !== null && outOfSight(shown, event.target)) {
            onToggle();
        }
    };
    return (
        <>
            {/* biome-ignore lint/a11y/noStaticElementInteractions: it only brings into sight what took the keyboard inside it; the button below is the control */}
            <div
                id={id}
                ref={body}
                className="said-body"
                data-folded={!open}
                data-cut={!open && cut}
                onFocus={reveal}
            >
                {children}
            </div>
            {(cut || open) && (
                <button
                    type="button"
                    className="said-more"
                    aria-expanded={open}
                    aria-controls={id}
                    onClick={onToggle}
                >
                    <svg className="said-more-chevron" viewBox="0 0 16 16" aria-hidden="true">
                        <path d="M4 6l4 4 4-4" />
                    </svg>
                    {open ? "Show less" : "Show all"}
                </button>
            )}
        </>
    );
}

/**
 * Once the words in `body` fold, the message they are in is scrolled back into sight if its top
 * went above the transcript's: what was below it moved up by all that was folded away, and the
 * button just pressed with it. After the fold is drawn, so the message is measured folded.
 */
function useBackInSight(body: RefObject<HTMLElement | null>, open: boolean) {
    const wasOpen = useRef(open);
    useLayoutEffect(() => {
        if (wasOpen.current && !open) {
            // The message, its label with it: the fold is drawn inside it.
            body.current?.parentElement?.scrollIntoView({ block: "nearest" });
        }
        wasOpen.current = open;
    }, [body, open]);
}

/**
 * Whether `target`, which just took the keyboard, is in what the fold leaves out: below the
 * lines shown, or shown only because the browser scrolled the folded words to bring it in.
 */
function outOfSight(folded: HTMLElement, target: Element): boolean {
    if (folded.scrollTop > 0) {
        return true;
    }
    return target.getBoundingClientRect().bottom > folded.getBoundingClientRect().bottom + 1;
}
