import { useEffect, useState } from "react";

/**
 * Gives the focus back to the button that had it as what calls this was first drawn, once that
 * goes: whoever hears the screen read goes on in the list where they left it. Not to a text
 * field, which would open the keyboard over the screen come back to.
 */
export function useFocusBack() {
    const [opener] = useState(() => document.activeElement);
    useEffect(
        () => () => {
            if (opener instanceof HTMLButtonElement) {
                // Drawn first: what lay under it takes no focus while it is still `inert`.
                requestAnimationFrame(() => opener.focus({ preventScroll: true }));
            }
        },
        [opener],
    );
}
