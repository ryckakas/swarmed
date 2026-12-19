// A read the Changes tab makes of one thing, such as a changed file's versions, kept on screen
// while it is read again, as the tab's own list of files is (`useChanges` in `Changes.tsx`).

import { useEffect, useState } from "react";

/**
 * What `read` gives, read again whenever `key` or `version` changes: `null` while `key` is first
 * read, and a message if the read failed. A new version of the same key keeps what is shown
 * until it is read again, so nothing goes blank meanwhile; what was read for another key is
 * never shown in its place. What is read is an object, so that it is told from a message.
 */
export function useKeptRead<T extends object>(
    key: string,
    version: number,
    read: () => Promise<T>,
): T | string | null {
    const [kept, setKept] = useState<{ key: string; said: T | string } | null>(null);
    // biome-ignore lint/correctness/useExhaustiveDependencies: the key stands for what is read; a new version means read again
    useEffect(() => {
        let current = true;
        read()
            .then((said) => current && setKept({ key, said }))
            .catch((error: unknown) => current && setKept({ key, said: String(error) }));
        return () => {
            current = false;
        };
    }, [key, version]);
    return kept?.key === key ? kept.said : null;
}
