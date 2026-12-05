import type { IssueState } from "../api/types";
import { labelTone } from "../issues";
import { Pill } from "./Pill";

/**
 * An issue's labels as pills, each coloured by what it means (`labelTone`), never by the colour
 * GitHub gives it. Their names are anyone's words, shown as plain text.
 */
export function IssueLabels({ labels }: { labels: string[] }) {
    return (
        <>
            {labels.map((label) => (
                <Pill key={label} tone={labelTone(label)}>
                    {label}
                </Pill>
            ))}
        </>
    );
}

/** An issue as GitHub draws one: a ring with a dot in it. */
export function IssuePaths() {
    return (
        <>
            <circle cx="8" cy="8" r="6.2" />
            <circle className="issue-dot" cx="8" cy="8" r="1.5" />
        </>
    );
}

/** A closed issue: the ring with a tick in it. */
function ClosedIssuePaths() {
    return (
        <>
            <circle cx="8" cy="8" r="6.2" />
            <path d="M5.5 8.2l1.8 1.8 3.3-3.6" />
        </>
    );
}

/**
 * Whether an issue is open or closed, as its icon: a ring with a dot in moss for an open one, a
 * ring with a tick for a closed one. A screen reader is told which in words.
 */
export function IssueStateIcon({ state }: { state: IssueState }) {
    const closed = state === "closed";
    return (
        <svg
            className="issue-state-icon"
            data-state={state}
            viewBox="0 0 16 16"
            role="img"
            aria-label={closed ? "Closed" : "Open"}
        >
            {closed ? <ClosedIssuePaths /> : <IssuePaths />}
        </svg>
    );
}
