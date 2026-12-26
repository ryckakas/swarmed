import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { api } from "../api";
import type { Session } from "../api/types";
import { useStore } from "../store";
import { titleDraft } from "../titles";
import { useWords } from "../useWords";
import { HighlightDot } from "./Highlight";
import { macOnly, onMacOnly } from "./OnTheMac";

/**
 * The session's title. Double-click it, or press Rename, to type a better one. What is typed is in
 * the store from the first change on (`titleDrafts`), so that its field is there with it again after
 * another session, or once saving it failed: then without the keyboard, which something else may
 * have by now, and which it would save as it lost it.
 */
export function SessionTitle({ session }: { session: Session }) {
    const words = useWords();
    const rename = useStore((state) => state.rename);
    const editTitle = useStore((state) => state.editTitle);
    const draft = useStore((state) => state.titleDrafts[session.id]);
    // The title as the field was opened with it here; `null` while nobody opened it.
    const [opened, setOpened] = useState<string | null>(null);
    const input = useRef<HTMLInputElement>(null);
    // A rename asked for elsewhere, by its shortcut, starts the same edit as the button here:
    // for this session only, though others may be on screen beside it.
    const asked = useStore((state) =>
        state.renameAsked?.sessionId === session.id ? state.renameAsked.count : null,
    );
    const seen = useRef(asked);
    useEffect(() => {
        if (asked !== null && asked !== seen.current) {
            seen.current = asked;
            setOpened(session.title);
            input.current?.focus();
        }
    }, [asked, session.title]);
    const title = session.title || words.untitled;

    if (opened === null && draft === undefined) {
        return (
            <div className="session-title-row">
                <HighlightDot colour={session.highlight} />
                <h1
                    title="Double-click to rename"
                    onDoubleClick={
                        onMacOnly("session_rename") ? undefined : () => setOpened(session.title)
                    }
                >
                    {title}
                </h1>
                {/* Shown under the pointer only, in room kept for it, so nothing moves. */}
                <button
                    type="button"
                    className="title-rename"
                    aria-label="Rename"
                    title="Rename"
                    onClick={() => setOpened(session.title)}
                    {...macOnly("session_rename")}
                >
                    <svg viewBox="0 0 16 16" aria-hidden="true">
                        <path d="M10.5 2.5l3 3-8 8H2.5v-3z" />
                        <path d="M9 4l3 3" />
                    </svg>
                </button>
            </div>
        );
    }
    const was = draft?.was ?? opened ?? session.title;
    const typed = draft?.typed ?? was;
    const over = () => {
        setOpened(null);
        editTitle(session.id, null);
    };
    const save = () => {
        const wanted = typed.trim();
        over();
        if (wanted !== "" && wanted !== session.title) {
            void rename(api, session.id, wanted);
        }
    };
    return (
        <input
            ref={input}
            className="session-title-input"
            aria-label="Session title"
            value={typed}
            maxLength={120}
            // biome-ignore lint/a11y/noAutofocus: only where the user just asked to type here
            autoFocus={opened !== null}
            onFocus={(event) => {
                // Written on by hand again, it stays open even once it says what it said before,
                // or once the session is called what could not be saved.
                setOpened(was);
                editTitle(session.id, titleDraft(typed, was));
                event.currentTarget.select();
            }}
            onChange={(event) => editTitle(session.id, titleDraft(event.target.value, was))}
            onKeyDown={endsBy({ Enter: save, Escape: over })}
            onBlur={save}
        />
    );
}

/** Has each key named in `ends` end the typing its own way. */
function endsBy(ends: Record<string, () => void>) {
    return (event: KeyboardEvent<HTMLInputElement>) => {
        if (Object.hasOwn(ends, event.key)) {
            ends[event.key]?.();
        }
    };
}
