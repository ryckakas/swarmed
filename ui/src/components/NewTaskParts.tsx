import { useEffect, useState } from "react";
import { api } from "../api";
import type { Issue, Project, Template } from "../api/types";
import { problemOf } from "../branchPrefix";
import { placeName } from "../chats";
import { type PlacedSession, pickUpSessions } from "../inbox";
import { FIRST_FILTER, issueCount } from "../issues";
import {
    chipText,
    type IssuesCard,
    type IssuesRead,
    issuesCard,
    issuesNote,
    LISTED,
    newTaskKeys,
    PROMPTS_SHOWN,
    promptsShown,
} from "../newTask";
import { skeletonWidth } from "../skeleton";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { capitalized, statusKind } from "../wording";
import { IssuePaths, IssueRowLine } from "./IssueLabels";
import { KeyLine } from "./KeyLine";
import { Pill } from "./Pill";
import { Skeleton } from "./Skeleton";
import { StatusMark, useStatusLabel } from "./StatusMark";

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

/**
 * The repository's open issues, read from GitHub once each time the screen shows the
 * repository, never again on a timer; `null` while they are read.
 */
function useFirstIssues(project: string): IssuesRead | null {
    const [read, setRead] = useState<IssuesRead | null>(null);
    useEffect(() => {
        let current = true;
        api.projectIssues(project, FIRST_FILTER)
            .then((list) => current && setRead({ project, list }))
            .catch((error: unknown) => current && setRead({ project, problem: problemOf(error) }));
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
 * view. Titles are anyone's words, shown as plain text. While GitHub is asked, the card stands
 * at its full size with skeleton rows and says so where "All" will be, so that nothing pops in.
 */
export function RepositoryIssues({ project }: { project: string }) {
    const card = issuesCard(useFirstIssues(project));
    const showIssues = useStore((state) => state.showIssues);
    return (
        <section
            className="new-task-section"
            aria-label={`Issues in ${project}`}
            aria-busy={card.kind === "loading"}
        >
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
                {card.kind === "loading" && (
                    <span className="new-task-section-asking">Asking GitHub…</span>
                )}
                {card.kind === "issues" && (
                    <button
                        type="button"
                        className="new-task-section-all"
                        onClick={() => showIssues({ project, issue: null })}
                    >
                        All {issueCount(card.list, FIRST_FILTER.limit)}
                    </button>
                )}
            </div>
            <IssuesRoom project={project} card={card} />
        </section>
    );
}

/** How wide a skeleton row draws its title and the parts of its line, a little apart row by row. */
function skeletonWidths(at: number) {
    return {
        title: skeletonWidth(at, 58, 7),
        label: skeletonWidth(at, 4, 1, "ch"),
        line: skeletonWidth(at, 28, 7),
    };
}

/**
 * The card's rows, in a room as tall as `LISTED` issue rows: skeleton rows stand in it while
 * GitHub is asked, and stay, unseen, under what takes their place, holding the room. The issues
 * then fill it from the top, or a note says why there are none, so the card keeps its size.
 */
function IssuesRoom({ project, card }: { project: string; card: IssuesCard }) {
    const note = issuesNote(card);
    return (
        <div className="new-task-list new-task-room" data-state={card.kind}>
            <div className="new-task-room-skeleton" aria-hidden="true">
                {Array.from({ length: LISTED }, (_, at) => skeletonWidths(at)).map((widths, at) => (
                    // biome-ignore lint/suspicious/noArrayIndexKey: the rows are alike and never move.
                    <div key={at} className="new-task-item new-task-item-skeleton">
                        <span className="new-task-item-title">
                            <Skeleton width={widths.title} />
                        </span>
                        <span className="new-task-item-line">
                            <Skeleton width="3ch" />
                            {/* As tall as a label, which most rows have, so none grows the room. */}
                            <Pill>
                                <Skeleton width={widths.label} />
                            </Pill>
                            <Skeleton width={widths.line} />
                        </span>
                    </div>
                ))}
            </div>
            {card.kind === "issues" && (
                <div className="new-task-room-rows">
                    {card.issues.map((issue) => (
                        <IssueStart key={issue.number} project={project} issue={issue} />
                    ))}
                </div>
            )}
            {note !== null && <p className="new-task-room-note">{note}</p>}
        </div>
    );
}

/**
 * One issue, which puts a prompt about it in the box when chosen. Its title and the line under
 * it keep to one line each, as tall as a skeleton row. The whole title shows under the pointer
 * at the head of the button's own hint, as a hint on the title would cover the button's; the
 * line under it stays cut short, as "All" opens the Issues view, which shows it whole.
 */
function IssueStart({ project, issue }: { project: string; issue: Issue }) {
    const startFromIssue = useStore((state) => state.startFromIssue);
    return (
        <button
            type="button"
            className="new-task-item"
            title={`${issue.title}. Puts a prompt about #${issue.number} in the box, for you to read and send`}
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
