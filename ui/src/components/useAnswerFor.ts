import { useEffect, useState } from "react";

/** How long typing has to pause before anything is asked, in milliseconds. */
export const PAUSE_MS = 180;

/** What came of asking for some words. */
export interface AnswerFor<T> {
    /** The words it was asked for, which need not be those typed by now. */
    words: string;
    /** `null` where asking failed. */
    found: T | null;
}

/** What came of the words typed so far. */
export interface Answering<T> {
    /** The last answer, for whichever words that was; `null` before the first. */
    answer: AnswerFor<T> | null;
    /** Whether one is still to come, for the words as they are. */
    asking: boolean;
}

/** When something is asked, beside each time the words change. */
interface Asks {
    /** Whether it is asked at all: anew once this is true again. */
    on?: boolean;
    /** Asked anew each time this changes. */
    tries?: number;
}

/**
 * What `ask` answered for the `words` typed, asked for once typing pauses: the last answer, kept
 * until the next, so that whoever shows it decides what becomes of one for older words. An answer
 * that comes once the words are others is dropped, or a slow one would take the place of a newer.
 * Nothing is asked for no words.
 *
 * `ask` has to stay the same function from one drawing to the next.
 */
export function useAnswerFor<T>(
    words: string,
    ask: (words: string) => Promise<T>,
    { on = true, tries = 0 }: Asks = {},
): Answering<T> {
    const [answer, setAnswer] = useState<AnswerFor<T> | null>(null);
    const [asking, setAsking] = useState(false);
    // biome-ignore lint/correctness/useExhaustiveDependencies: asked anew whenever `tries` changes
    useEffect(() => {
        if (!on || words === "") {
            return;
        }
        let current = true;
        setAsking(true);
        const settled = (found: T | null) => {
            if (current) {
                setAnswer({ words, found });
                setAsking(false);
            }
        };
        const timer = setTimeout(() => ask(words).then(settled, () => settled(null)), PAUSE_MS);
        return () => {
            current = false;
            clearTimeout(timer);
            setAsking(false);
        };
    }, [words, ask, on, tries]);
    return { answer, asking };
}
