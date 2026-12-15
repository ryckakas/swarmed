import { Fragment } from "react";
import type { Issue, IssueState } from "../api/types";
import { issueComments, issueRef, issueWhoAndWhen, labelTone, refSaid } from "../issues";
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

/**
 * What a list says of an issue under its title: its number or key, its labels, then who opened it,
 * whether it is assigned to the user, when it last changed and how many comments it has, "#428
 * · bug · sam · assigned to you · changed today · 3 comments". What says the issue is the
 * user's own stands out in the accent.
 */
export function IssueRowLine({ issue, className }: { issue: Issue; className: string }) {
    const parts = issueWhoAndWhen(issue, Date.now() / 1000);
    const comments = issueComments(issue.comment_count);
    return (
        <span className={className}>
            <span className="mono">{refSaid(issueRef(issue))}</span>
            {issue.labels.length > 0 && (
                <>
                    <span aria-hidden="true">·</span>
                    <IssueLabels labels={issue.labels} />
                </>
            )}
            {parts.map((part) => (
                <Fragment key={part.said}>
                    <span aria-hidden="true">·</span>
                    <span className={part.yours ? "issue-yours" : undefined}>{part.said}</span>
                </Fragment>
            ))}
            {comments !== "" && (
                <>
                    <span aria-hidden="true">·</span>
                    <span>{comments}</span>
                </>
            )}
        </span>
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
