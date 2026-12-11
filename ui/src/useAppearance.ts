import { useEffect } from "react";
import { applyAppearance, customCss, drawCustom } from "./appearance";
import { useStore } from "./store";
import { drawUserStylesheet } from "./stylesheet";

/**
 * Draws the window as the user's settings, custom layout and own stylesheet say, and again as
 * they change: the main window and every session's own window alike.
 */
export function useAppearance() {
    const settings = useStore((state) => state.settings);
    const customLayout = useStore((state) => state.customLayout);
    const userCss = useStore((state) => state.stylesheet?.applied ?? "");
    useEffect(() => {
        applyAppearance(document.documentElement, settings, customLayout);
        drawCustom(document, customCss(settings, customLayout));
        // After the custom layout's, so that the user's own wins where they disagree.
        drawUserStylesheet(document, userCss);
    }, [settings, customLayout, userCss]);
}
