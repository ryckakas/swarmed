import type { ReactNode } from "react";

interface UsageFoldProps {
    /** What the list is, on the line that unfolds it. */
    name: string;
    /** How many it holds, faint beside the name. */
    detail: string;
    /** A figure for the whole list, at the line's end where the figures around it have theirs. */
    figure?: string;
    children: ReactNode;
}

/**
 * A detailed list in Storage and activity, folded under one line as the settings' other folds
 * are, so that the totals around it read first. It is closed whenever the settings open: nothing
 * remembers it. A `<details>`, so that click, Enter and Space open it and its state is announced
 * as expanded or collapsed; what is inside stays mounted while folded, so its figures follow
 * the chart's range or a new measure, open or not.
 */
export function UsageFold({ name, detail, figure, children }: UsageFoldProps) {
    return (
        <details className="usage-fold">
            <summary>
                <span className="mcp-group-fold" aria-hidden="true">
                    ›
                </span>
                <span className="usage-name">{name}</span>
                <span className="usage-fold-detail">{detail}</span>
                {figure !== undefined && <span className="usage-fold-figure">{figure}</span>}
            </summary>
            {children}
        </details>
    );
}
