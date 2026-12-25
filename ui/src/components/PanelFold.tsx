import type { ReactNode } from "react";
import { type PanelPart, partFolded } from "../panelFolds";
import { useStore } from "../store";

/** Whether a part of the task panel is folded for the task or repository `id` (`panelFolds.ts`). */
export function usePanelFolded(part: PanelPart, id: number): boolean {
    return useStore((state) => partFolded(state.panelFolds, part, id));
}

/**
 * The heading of a part of the task panel, pressed to fold the part away or show it again. It is
 * the line the part begins with anyway, so that a part that folds is no taller for it; what the
 * line says stays when folded, on one line.
 */
export function FoldButton(props: {
    part: PanelPart;
    id: number;
    /** What folds away, as its title names it: "the pull request". */
    what: string;
    /** The line's own words, for its title while folded, where a long line is cut short. */
    said?: string;
    children: ReactNode;
}) {
    const { part, id, what, said, children } = props;
    const folded = usePanelFolded(part, id);
    const toggle = useStore((state) => state.togglePanelPart);
    const shows = said === undefined ? `Shows ${what}` : `${said}\nShows ${what}`;
    return (
        <button
            type="button"
            className="panel-fold"
            aria-expanded={!folded}
            title={folded ? shows : `Folds ${what} away`}
            onClick={() => toggle(part, id)}
        >
            <FoldChevron open={!folded} />
            <span className="panel-fold-said">{children}</span>
        </button>
    );
}

/** The chevron of a part that folds: to the side while folded, down while open. */
export function FoldChevron({ open }: { open: boolean }) {
    return (
        <svg className="pull-fold-chevron" viewBox="0 0 10 10" aria-hidden="true" data-open={open}>
            <path d="M3.5 1.5 7 5 3.5 8.5" />
        </svg>
    );
}

/**
 * What folds away under a `FoldButton`. Hidden, never taken out: what was typed in it, such as a
 * pull request's description, and what it reads stay.
 */
export function FoldBody({ folded, children }: { folded: boolean; children: ReactNode }) {
    return (
        <div className="panel-fold-body" hidden={folded}>
            {children}
        </div>
    );
}
