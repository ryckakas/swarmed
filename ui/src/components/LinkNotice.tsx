import {
    type LinkedMind,
    linkChoseSaid,
    linkLeftOut,
    linkNoteSaid,
    linkShown,
    linkUseSaid,
} from "../links";
import { useStore } from "../store";
import { useWords } from "../useWords";

/** What New task picked for the link placed in its box, and what it did not (`linkedMind`). */
export type LinkNoted = Pick<LinkedMind, "chose" | "notChosen">;

/**
 * The note under New task's box about a `swarmed://` link held beside it (`links.ts`). Placed,
 * it says the box's text came from a link and nothing was sent, names the agent and model the
 * link chose and what it did not, with Dismiss, which only takes the note away. Waiting beside
 * what was typed, it shows the link's text as plain text, held to a few lines that scroll, so
 * the note keeps one size while shown, with Replace, Add below and Dismiss; a link with no text
 * says what it asks for, with Use and Dismiss. Either way it names what was left out of it.
 */
export function LinkNotice(props: { home: string; noted: LinkNoted }) {
    const { home, noted } = props;
    const linked = useStore((state) => state.newTaskLinked[home] ?? null);
    const takeLink = useStore((state) => state.takeLink);
    const words = useWords();
    const shown = linkShown(linked);
    if (shown === null || linked === null) {
        return null;
    }
    const waiting = shown === "waiting";
    const blank = linked.text.trim() === "";
    // A link that waits has chosen nothing yet: what it chose, or would not, is said once taken.
    const lines = waiting
        ? linkLeftOut(linked.ignored, [], words)
        : [
              ...linkChoseSaid(noted.chose, words),
              ...linkLeftOut(linked.ignored, noted.notChosen, words),
          ];
    return (
        <div className="link-notice" role="status" data-shown={shown}>
            <div className="link-notice-words">
                <p>{linkNoteSaid(linked, words)}</p>
                {waiting && !blank && <p className="link-notice-text">{linked.text}</p>}
                {lines.map((line) => (
                    <p key={line} className="link-notice-left">
                        {line}
                    </p>
                ))}
            </div>
            <span className="link-notice-buttons">
                {waiting && !blank && (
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
                {waiting && blank && (
                    <button
                        type="button"
                        className="button"
                        title="Pick what the link asks for; the box keeps what you typed"
                        onClick={() => takeLink(home, "use")}
                    >
                        {linkUseSaid(linked, words)}
                    </button>
                )}
                <button
                    type="button"
                    className="button"
                    title={waiting ? "Drop the link; the box keeps what you typed" : undefined}
                    onClick={() => takeLink(home, "dismiss")}
                >
                    Dismiss
                </button>
            </span>
        </div>
    );
}
