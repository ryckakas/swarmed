import { type RefObject, useEffect } from "react";

/**
 * Closes what is open when the user presses Escape or clicks anywhere outside `inside`: a
 * popover laid over the window, such as the usage overview or the context card, which is no
 * dialog and holds nothing in.
 */
export function useDismiss(
    inside: RefObject<HTMLElement | null>,
    open: boolean,
    setOpen: (open: boolean) => void,
) {
    useEffect(() => {
        if (!open) {
            return;
        }
        const onPointer = (event: PointerEvent) => {
            if (!inside.current?.contains(event.target as Node)) {
                setOpen(false);
            }
        };
        const onKey = (event: KeyboardEvent) => {
            if (event.key === "Escape") {
                setOpen(false);
            }
        };
        document.addEventListener("pointerdown", onPointer);
        document.addEventListener("keydown", onKey);
        return () => {
            document.removeEventListener("pointerdown", onPointer);
            document.removeEventListener("keydown", onKey);
        };
    }, [inside, open, setOpen]);
}
