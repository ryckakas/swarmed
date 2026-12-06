import { useEffect, useState } from "react";
import { api } from "../api";
import type { Issue, IssueList, Project, Template } from "../api/types";
import { problemOf } from "../branchPrefix";
import { placeName } from "../chats";
import { type PlacedSession, pickUpSessions } from "../inbox";
import { FIRST_FILTER, issueCount } from "../issues";
import { chipText, newTaskKeys, PROMPTS_SHOWN, promptsShown } from "../newTask";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { capitalized, statusKind } from "../wording";
import { IssuePaths, IssueRowLine } from "./IssueLabels";
import { KeyLine } from "./KeyLine";
import { StatusMark, useStatusLabel } from "./StatusMark";

/** How many issues, and how many sessions to go back to, the screen lists under the box. */
const LISTED = 3;

/**
 * The user's saved prompts under the box, each a chip by its label or else its name: choosing one
 * puts it in the box as the `/` list would, its first place to fill in selected. The first few,
 * in the order the user keeps them in, stand there; "More…" shows the rest. Nothing while none is
 * saved.
 */
export function PromptChips(props: { templates: Template[]; onChoose(text: string): void }) {
    const words = useWords();
    const [all, setAll] = useState(false);
    if (props.templates.length === 0) {
        return null;
    }
    const { shown } = promptsShown(props.templates, all);
    const named = capitalized(words.terms.prompts);
    return (
        <div className="prompt-chips">
            <span className="prompt-chips-label">{named}</span>
            {shown.map((template) => (
                <button
                    key={template.name}
                    type="button"
                    className={
                        template.label.trim() === ""
                            ? "prompt-chip"
                            : "prompt-chip prompt-chip-labelled"
                    }
                    title={`/${template.name} puts it in the box: ${template.text}`}
                    onClick={() => props.onChoose(template.text)}
                >
                    {chipText(template)}
                </button>
            ))}
            {props.templates.length > PROMPTS_SHOWN && (
                <button
                    type="button"
                    className="prompt-chips-more"
                    aria-expanded={all}
                    onClick={() => setAll(!all)}
                >
                    {all ? "Fewer" : "More…"}
                </button>
            )}
        </div>
    );
}

/** A repository's first issues as read for the screen, or why they could not be. */
interface IssuesRead {
    project: string;
    list: IssueList | null;
    problem: string | null;
}

/**
 * The repository's open issues, read from GitHub once each time the screen shows the
 * repository, never again on a timer; `null` while they are read.
 */
function useFirstIssues(project: string): IssuesRead | null {
    const [read, setRead] = useState<IssuesRead | null>(null);
    useEffect(() => {
        let current = true;
        api.projectIssues(project, FIRST_FILTER)
            .then((list) => current && setRead({ project, list, problem: null }))
            .catch(
                (error: unknown) =>
                    current && setRead({ project, list: null, problem: problemOf(error) }),
            );
        return () => {
            current = false;
        };
    }, [project]);
    // What was read for another repository is never shown under this one's name.
    return read?.project === project ? read : null;
}

/**
 * The repository's latest open issues beside the box: choosing one puts a prompt about it in
 * the box, for the user to read and send, as "Start" in the Issues view does. "All" opens that
 * view. Titles are anyone's words, shown as plain text.
 */
export function RepositoryIssues({ project }: { project: string }) {
    const read = useFirstIssues(project);
    const showIssues = useStore((state) => state.showIssues);
    const list = read?.list?.unavailable === null ? read.list : null;
    const issues = list?.issues ?? [];
    return (
        <section className="new-task-section" aria-label={`Issues in ${project}`}>
            <div className="new-task-section-head">
                <svg
                    className="new-task-section-icon"
                    data-tone="moss"
                    viewBox="0 0 16 16"
                    aria-hidden="true"
                >
                    <IssuePaths />
                </svg>
                <h2>Issues in {project}</h2>
                {list !== null && issues.length > 0 && (
                    <button
                        type="button"
                        className="new-task-section-all"
                        onClick={() => showIssues({ project, issue: null })}
                    >
                        All {issueCount(list, FIRST_FILTER.limit)}
                    </button>
                )}
            </div>
            {issues.length > 0 ? (
                <div className="new-task-list">
                    {issues.slice(0, LISTED).map((issue) => (
                        <IssueStart key={issue.number} project={project} issue={issue} />
                    ))}
                </div>
            ) : (
                <p className="new-task-section-note">{issuesNote(read)}</p>
            )}
        </section>
    );
}

/** What the issues section says in place of a list: while asking, why there is none, or none. */
function issuesNote(read: IssuesRead | null): string {
    if (read === null) {
        return "Asking GitHub…";
    }
    if (read.problem !== null) {
        return `The issues could not be read: ${read.problem}`;
    }
    const unavailable = read.list?.unavailable ?? null;
    return unavailable === null
        ? "No open issues."
        : `No issues can be listed here: ${unavailable}`;
}

/** One issue, which puts a prompt about it in the box when chosen. */
function IssueStart({ project, issue }: { project: string; issue: Issue }) {
    const startFromIssue = useStore((state) => state.startFromIssue);
    return (
        <button
            type="button"
            className="new-task-item"
            title={`Puts a prompt about #${issue.number} in the box, for you to read and send`}
            onClick={() => startFromIssue(project, issue)}
        >
            <span className="new-task-item-title">{issue.title}</span>
            <IssueRowLine issue={issue} className="new-task-item-line" />
        </button>
    );
}

/**
 * Sessions to go back to: those that wait for the user first, then the others, the one active
 * last first (`pickUpSessions`), each with its moving status mark. Nothing while there is none.
 */
export function PickUp({ projects }: { projects: Project[] }) {
    const words = useWords();
    const items = pickUpSessions(projects, Date.now(), LISTED);
    if (items.length === 0) {
        return null;
    }
    return (
        <section className="new-task-section" aria-label={words.pickUp}>
            <div className="new-task-section-head">
                <svg className="new-task-section-icon" viewBox="0 0 16 16" aria-hidden="true">
                    <circle cx="8" cy="8" r="6.2" />
                    <path d="M8 4.6V8l2.4 1.5" />
                </svg>
                <h2>{words.pickUp}</h2>
            </div>
            <div className="new-task-list">
                {items.map((item) => (
                    <PickUpRow key={item.session.id} item={item} />
                ))}
            </div>
        </section>
    );
}

/** One session to go back to: its mark, title and place, and its status in words. */
function PickUpRow({ item }: { item: PlacedSession }) {
    const words = useWords();
    const open = useStore((state) => state.open);
    const { session } = item;
    const status = useStatusLabel(session.status, session.unread, session.background);
    return (
        <button
            type="button"
            className="new-task-item new-task-item-session"
            data-kind={statusKind(session.status, session.unread)}
            onClick={() => void open(api, session.id)}
        >
            <StatusMark
                status={session.status}
                unread={session.unread}
                background={session.background}
                label={status}
            />
            <span className="new-task-item-text">
                <span className="new-task-item-title">{session.title || words.untitled}</span>
                <span className="new-task-item-place">
                    {placeName(item.project, words)} / {item.task}
                </span>
            </span>
            <span className="new-task-item-status" aria-hidden="true">
                {status}
            </span>
        </button>
    );
}

/** The keys that matter here, at the foot of the screen, as the shortcuts table has them. */
export function NewTaskKeys({ chat }: { chat: boolean }) {
    const words = useWords();
    return (
        <div className="new-task-keys">
            <KeyLine hints={newTaskKeys(words, chat)} />
        </div>
    );
}
