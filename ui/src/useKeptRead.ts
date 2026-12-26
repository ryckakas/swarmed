// A read the task panel makes of one thing (a list of changes, a file's diff or its versions), kept
// on screen while it is read again. In a window elsewhere it goes over a link that can be lost at
// any moment: what was read before stays then, as it is still the last that is known, and is read
// again as soon as the Mac can be reached.

import { useEffect, useState } from "react";
import { LinkError } from "./api/client";
import { READ_AGAIN } from "./linkShown";
import { nextTry } from "./tries";

/** What was last read, and for which key; words in its place where it could not be. */
export interface Kept<T> {
    key: string;
    said: T | string;
}

/**
 * What is kept once reading `key` failed with `error`: why, but for want of the link what was read
 * of it before.
 */
export function keptAfterFailure<T extends object>(
    kept: Kept<T> | null,
    key: string,
    error: unknown,
): Kept<T> {
    const stays = error instanceof LinkError && kept?.key === key && typeof kept.said === "object";
    return stays ? kept : { key, said: String(error) };
}

/** What is kept once a first part of `key` was read: that, unless it was read whole before. */
export function keptEarly<T extends object>(kept: Kept<T> | null, key: string, said: T): Kept<T> {
    return kept?.key === key && typeof kept.said === "object" ? kept : { key, said };
}

/**
 * What `read` gives, read again whenever `key` or `version` changes: `null` while `key` is first
 * read, and a message if the read failed. A new version of the same key keeps what is shown
 * until it is read again, so nothing goes blank meanwhile; what was read for another key is
 * never shown in its place. What is read is an object, so that it is told from a message.
 *
 * With `null` for a key nothing is read yet. While `held`, nothing is read and nothing that was
 * asked for comes in, so that what is shown stays as it is; it is read again as that ends. `read`
 * may show a part before all is there (`early`), which only a first read does.
 */
export function useKeptRead<T extends object>(
    key: string | null,
    version: number | string,
    read: (early: (said: T) => void) => Promise<T>,
    held = false,
): T | string | null {
    const [kept, setKept] = useState<Kept<T> | null>(null);
    // biome-ignore lint/correctness/useExhaustiveDependencies: the key stands for what is read; a new version means read again
    useEffect(() => {
        if (key === null || held) {
            return;
        }
        let current = true;
        const keep = (next: (was: Kept<T> | null) => Kept<T>) => current && setKept(next);
        const failed = (error: unknown) => {
            keep((was) => keptAfterFailure(was, key, error));
            if (error instanceof LinkError) {
                // The link may never have been lost, and then no new one says to read again.
                void nextTry(READ_AGAIN).then(() => current && attempt());
            }
        };
        const attempt = () =>
            read((said) => keep((was) => keptEarly(was, key, said))).then(
                (said) => keep(() => ({ key, said })),
                failed,
            );
        void attempt();
        return () => {
            current = false;
        };
    }, [key, version, held]);
    return kept !== null && kept.key === key ? kept.said : null;
}
