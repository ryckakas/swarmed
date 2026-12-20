import { linkLeftOut, linkShown, type NotChosen } from "../links";
import { useStore } from "../store";
import { useWords } from "../useWords";

/**
 * The note under New task's box about a `swarmed://` link held beside it (`links.ts`). Placed,
 * it says the box's text came from a link and nothing was sent, with Dismiss, which only takes
 * the note away. Waiting beside what was typed, it shows the link's text as plain text, held to
 * a few lines that scroll, so the note keeps one size while shown, with Replace, Add below and
 * Dismiss. Either way it names what the link asked for that was left out or not chosen.
 */
export function LinkNotice(props: { home: string; typed: string; notChosen: NotChosen[] }) {
    const { home, typed } = props;
    const linked = useStore((state) => state.newTaskLinked[home] ?? null);
    const takeLink = useStore((state) => state.takeLink);
    const words = useWords();
    const shown = linkShown(typed, linked);
    if (shown === null || linked === null) {
        return null;
    }
    const waiting = shown === "waiting";
    // A link that waits has chosen nothing yet: what it would not choose is said once taken.
    const leftOut = linkLeftOut(linked.ignored, waiting ? [] : props.notChosen, words);
    let said = "From a link: nothing was sent. Read it before you send it.";
    if (waiting) {
        said = "A link brought this, kept apart from what you typed. Nothing was sent.";
    } else if (linked.text.trim() === "") {
        said = "Opened from a link: nothing was sent.";
    }
    return (
        <div className="link-notice" role="status" data-shown={shown}>
            <div className="link-notice-words">
                <p>{said}</p>
                {waiting && <p className="link-notice-text">{linked.text}</p>}
                {leftOut.map((line) => (
                    <p key={line} className="link-notice-left">
                        {line}
                    </p>
                ))}
            </div>
            <span className="link-notice-buttons">
                {waiting && (
                    <>
                        <button
                            type="button"
                            className="button"
                            title="Put the link's text in the box in place of what you typed"
                            onClick={() => takeLink(home, "replace")}
                        >
                            Replace
                        </button>
                        <button
                            type="button"
                            className="button"
                            title="Put the link's text in the box below what you typed"
                            onClick={() => takeLink(home, "below")}
                        >
                            Add below
                        </button>
                    </>
                )}
                <button
                    type="button"
                    className="button"
                    title={
                        waiting ? "Drop the link's text; the box keeps what you typed" : undefined
                    }
                    onClick={() => takeLink(home, "dismiss")}
                >
                    Dismiss
                </button>
            </span>
        </div>
    );
}
