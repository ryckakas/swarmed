import type { ReactNode } from "react";
import { type IssueLink, linkRef, refSaid, trackerWords } from "../issues";
import type { PullLink } from "../reviewing";
import { useWords } from "../useWords";
import { IssuePaths } from "./IssueLabels";

interface BoxChipProps {
    /** What the chip names, in full, for the pointer. */
    title: string;
    /** What its × does, which is also the ×'s name. */
    remove: string;
    onRemove(): void;
    /** Moss for what the task is for, such as an issue; outlined otherwise. */
    tone?: "moss";
    /** The icon before the words. */
    icon: ReactNode;
    children: ReactNode;
}

/**
 * A chip over the box for what a new task is for, or also runs on, with a × of its own that
 * takes it off: the issue, the pull request, another agent.
 */
export function BoxChip(props: BoxChipProps) {
    return (
        <span className="box-chip" data-tone={props.tone} title={props.title}>
            {props.icon}
            {props.children}
            <button
                type="button"
                className="box-chip-remove"
                aria-label={props.remove}
                title={props.remove}
                onClick={props.onRemove}
            >
                <svg viewBox="0 0 16 16" aria-hidden="true">
                    <path d="M4.5 4.5l7 7M11.5 4.5l-7 7" />
                </svg>
            </button>
        </span>
    );
}

/**
 * The issue a new task is for, by its number or its Linear or Jira key, with a way to start it
 * for none.
 */
export function IssueChip({ issue, onRemove }: { issue: IssueLink | null; onRemove(): void }) {
    if (issue === null) {
        return null;
    }
    const named = refSaid(linkRef(issue));
    const where = trackerWords(issue.tracker_issue?.tracker ?? null);
    return (
        <BoxChip
            tone="moss"
            icon={
                <svg viewBox="0 0 16 16" aria-hidden="true">
                    <IssuePaths />
                </svg>
            }
            title={`Started for ${where} issue ${named}: ${issue.title}`}
            remove={`Not for issue ${named}`}
            onRemove={onRemove}
        >
            For issue {named}
        </BoxChip>
    );
}

/** The pull request a new task works on, with a way to start it on none. */
export function PullChip({ pull, onRemove }: { pull: PullLink | null; onRemove(): void }) {
    const words = useWords();
    if (pull === null) {
        return null;
    }
    const made = pull.fork
        ? `a copy of the head of #${pull.number}`
        : `the ${words.terms.branch} ${pull.head}`;
    return (
        <BoxChip
            tone="moss"
            icon={
                <svg viewBox="0 0 16 16" aria-hidden="true">
                    <circle cx="4.5" cy="3.5" r="1.5" />
                    <circle cx="4.5" cy="12.5" r="1.5" />
                    <circle cx="11.5" cy="12.5" r="1.5" />
                    <path d="M4.5 5v6M11.5 11V6.5a2 2 0 0 0-2-2H7" />
                </svg>
            }
            title={`Made on ${made}: ${pull.title}`}
            remove={`Not on ${words.terms.pullRequest} #${pull.number}`}
            onRemove={onRemove}
        >
            On {words.terms.pullRequest} #{pull.number}
        </BoxChip>
    );
}
