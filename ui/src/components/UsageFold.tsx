import type { ReactNode } from "react";

interface UsageFoldProps {
    /** What the list is, on the line that unfolds it. */
    name: string;
    /** How many it holds, quieter beside the name. */
    detail: string;
    /** A figure for the whole list, at the line's end where the figures around it have theirs. */
    figure?: string;
    /** The part of the bar across On disk it stands for, whose colour it shows before its name. */
    swatch?: "worktrees" | "removed" | "own";
    children: ReactNode;
}

/**
 * A detailed list in Storage and activity, folded under one line as the settings' other folds
 * are, so that the totals around it read first. It is closed whenever the settings open: nothing
 * remembers it. A `<details>`, so that click, Enter and Space open it and its state is announced
 * as expanded or collapsed; what is inside stays mounted while folded, so its figures follow
 * the chart's range or a new measure, open or not.
 */
export function UsageFold({ name, detail, figure, swatch, children }: UsageFoldProps) {
    return (
        <details className="usage-fold">
            <summary>
                <svg
                    className="fold-chevron usage-fold-chevron"
                    viewBox="0 0 10 10"
                    aria-hidden="true"
                >
                    <path d="M3.5 1.5 7 5 3.5 8.5" />
                </svg>
                {swatch && <i className="disk-swatch" data-part={swatch} aria-hidden="true" />}
                <span className="usage-fold-name">{name}</span>
                <span className="usage-fold-detail">{detail}</span>
                {figure !== undefined && <span className="usage-fold-figure">{figure}</span>}
            </summary>
            <div className="usage-fold-body">{children}</div>
        </details>
    );
}

/** A part's heading, with what holds for all of it beside it, and buttons at its end. */
export function PartHead({
    title,
    hint,
    children,
}: {
    title: string;
    hint?: ReactNode;
    children?: ReactNode;
}) {
    return (
        <div className="usage-head">
            <h3>{title}</h3>
            {hint && <span className="usage-head-hint">{hint}</span>}
            {children && <span className="usage-head-end">{children}</span>}
        </div>
    );
}
