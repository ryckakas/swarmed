import { useLayoutEffect, useState } from "react";
import { api } from "../api";
import { useAnswerFor } from "../components/useAnswerFor";
import { partsStanding, type Searched, searchedAfter, searchedWords } from "../searching";
import { useStore } from "../store";

const askNames = (words: string) => api.find(words);
const askSaid = (words: string) => api.sessionsSearch(words);

/** What the Search tab shows, and how it stands with the words typed. */
export interface Searching {
    /** The words typed, as they are asked for; empty for none. */
    words: string;
    /** What was found, for older words until the names for these came. */
    shown: Searched | null;
    stands: ReturnType<typeof partsStanding>;
    tryAgain(): void;
}

/**
 * Searches for the words typed. They are asked for only while the Mac can be reached, and anew each
 * time it can be again, so that nobody has to type twice for a link that was lost. What was found is
 * in the store (`phoneSearch`), where it is there again at once as the tab is.
 */
export function useSearched(): Searching {
    const words = searchedWords(useStore((state) => state.searchWords));
    const up = useStore((state) => state.link.up);
    const kept = useStore((state) => state.phoneSearch.shown);
    const setPhoneSearch = useStore((state) => state.setPhoneSearch);
    const [tries, setTries] = useState(0);
    const names = useAnswerFor(words, askNames, { on: up, tries });
    const said = useAnswerFor(words, askSaid, { on: up, tries });
    const shown = searchedAfter(kept, words, names.answer, said.answer);
    useLayoutEffect(() => {
        if (shown !== kept) {
            setPhoneSearch({ shown });
        }
    }, [shown, kept, setPhoneSearch]);
    return {
        words,
        shown,
        stands: partsStanding(words, shown, names, said, up),
        tryAgain: () => setTries((before) => before + 1),
    };
}
