import type { ReactNode } from "react";
import type { MarkColour } from "../api/types";
import { FoldChevron } from "../components/TreeParts";

interface FoldProps {
    heading: "h2" | "h3";
    folded: boolean;
    highlight?: MarkColour | null;
    onToggle(): void;
    children: ReactNode;
}

/** A name that folds away what is under it and brings it back; all of its row is the button. */
export function Fold({
    heading: Heading,
    folded,
    highlight = null,
    onToggle,
    children,
}: FoldProps) {
    return (
        <Heading className="phone-fold">
            <button
                type="button"
                className="phone-row"
                data-highlight={highlight ?? undefined}
                aria-expanded={!folded}
                onClick={onToggle}
            >
                <FoldChevron />
                {children}
            </button>
        </Heading>
    );
}

interface QuietFoldProps {
    shown: boolean;
    onToggle(): void;
    children: ReactNode;
}

/** A quiet line that unfolds into what is put aside: snoozed and closed sessions, finished tasks. */
export function QuietFold({ shown, onToggle, children }: QuietFoldProps) {
    return (
        <button
            type="button"
            className="phone-row phone-quiet"
            aria-expanded={shown}
            onClick={onToggle}
        >
            <FoldChevron />
            {children}
        </button>
    );
}
