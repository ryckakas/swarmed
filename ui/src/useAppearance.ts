import { useEffect } from "react";
import type { CustomLayout } from "./api/types";
import { type Appearance, applyAppearance, customCss, drawCustom } from "./appearance";
import { appearanceOf, customLayoutOf, stylesheetOf } from "./look";
import { useStore } from "./store";
import { drawUserStylesheet } from "./stylesheet";

/**
 * Draws the window as the user's settings, custom layout and own stylesheet say, and again as
 * they change: the main window and every session's own window alike. In the phone app what is kept
 * of them stands in until the host has said them (`look.ts`).
 */
export function useAppearance() {
    const chosen = useStore(appearanceOf);
    const customLayout = useStore(customLayoutOf);
    const userCss = useStore(stylesheetOf);
    useEffect(
        () => drawIn(document, chosen, customLayout, userCss),
        [chosen, customLayout, userCss],
    );
}

/** Draws `page` in what the user chose, their custom layout and their own stylesheet. */
export function drawIn(
    page: Document,
    chosen: Appearance | null,
    customLayout: CustomLayout | null,
    userCss: string,
) {
    applyAppearance(page.documentElement, chosen, customLayout);
    drawCustom(page, customCss(chosen, customLayout));
    // After the custom layout's, so that the user's own wins where they disagree.
    drawUserStylesheet(page, userCss);
}
