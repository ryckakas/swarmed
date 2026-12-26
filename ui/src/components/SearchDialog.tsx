import type { KeyboardEvent } from "react";
import { api } from "../api";
import type { SearchHit } from "../api/types";
import { placeName } from "../chats";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { Dialog } from "./Dialog";
import { useAnswerFor } from "./useAnswerFor";

/** Down from the box goes into the results, and up and down move between them. */
function moveFocus(event: KeyboardEvent<HTMLElement>) {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (step === undefined) {
        return;
    }
    const stops = [
        ...event.currentTarget.querySelectorAll<HTMLElement>(".search-box, .search-hit"),
    ];
    const next = stops[stops.indexOf(document.activeElement as HTMLElement) + step];
    if (next) {
        event.preventDefault();
        next.focus();
    }
}

/**
 * Finds a conversation again by what was said in it, in any repository, closed sessions
 * included. Choosing one opens it, reopening it first if it was closed.
 */
export function SearchDialog() {
    const words = useWords();
    const open = useStore((state) => state.searchOpen);
    const showSearch = useStore((state) => state.showSearch);
    const openSession = useStore((state) => state.open);
    const refresh = useStore((state) => state.refresh);
    const report = useStore((state) => state.report);
    // In the store, so that it lasts while the dialog is closed, and the palette can open the
    // search with words of its own (`showSearch`).
    const query = useStore((state) => state.searchWords);
    const setQuery = useStore((state) => state.setSearchWords);

    if (!open) {
        return null;
    }
    const go = (hit: SearchHit) => {
        showSearch(false);
        // A closed session is put back in the sidebar before it can be shown.
        const ready = hit.closed
            ? api.sessionReopen(hit.session_id).then(() => refresh(api))
            : Promise.resolve();
        ready.then(() => openSession(api, hit.session_id)).catch(report);
    };
    return (
        // What was typed is kept for the next time it opens, so a click beside it loses nothing.
        <Dialog
            title="Search conversations"
            size="medium"
            closeOnBackdrop={true}
            onClose={() => showSearch(false)}
            onKeyDown={moveFocus}
        >
            <input
                className="search-box"
                type="search"
                aria-label="Search conversations"
                placeholder={words.searchPlaceholder}
                value={query}
                onChange={(event) => setQuery(event.target.value)}
            />
            {query.trim() !== "" && <Hits query={query} onGo={go} />}
        </Dialog>
    );
}

const askSaid = (query: string) => api.sessionsSearch(query);

interface HitsProps {
    query: string;
    onGo(hit: SearchHit): void;
}

/** What was found for the words typed so far. It goes with them: words typed anew start empty. */
function Hits({ query, onGo }: HitsProps) {
    const words = useWords();
    const { answer } = useAnswerFor(query, askSaid);
    if (answer === null) {
        return null;
    }
    const hits = answer.found ?? [];
    if (hits.length === 0) {
        return <p>Nobody said that.</p>;
    }
    return hits.map((hit) => (
        <button key={hit.session_id} type="button" className="search-hit" onClick={() => onGo(hit)}>
            <span className="search-hit-head">
                <span className="inbox-title">{hit.title || words.untitled}</span>
                <span className="inbox-place">
                    {placeName(hit.project, words)} / {hit.task}
                    {hit.closed && ", closed"}
                    {hit.matches > 1 && `, ${hit.matches} places`}
                </span>
            </span>
            <span className="search-snippet">
                {hit.by_user ? "You: " : ""}
                {hit.snippet}
            </span>
        </button>
    ));
}
