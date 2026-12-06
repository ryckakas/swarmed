import { useEffect, useMemo, useState } from "react";
import { api } from "../api";
import type { Issue, IssueComment, IssueDetail, IssueFilter, IssueList, Task } from "../api/types";
import { problemOf } from "../branchPrefix";
import { issueLeavesOut } from "../issueHtml";
import {
    ageOf,
    authorLetter,
    FIRST_FILTER,
    type IssueRowsShown,
    type IssuesTarget,
    issueCount,
    issueOpened,
    issueRowsShown,
    issuesAsking,
    issuesBeyond,
    issuesCloseBeside,
    issueTasks,
    STATE_CHOICES,
    shownIssues,
    WHO_CHOICES,
} from "../issues";
import { skeletonWidth } from "../skeleton";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { Dialog } from "./Dialog";
import { FindBox } from "./FindBox";
import { IconButton, OpenOutIcon, ReloadIcon } from "./IconButton";
import { IssueLabels, IssuePaths, IssueRowLine, IssueStateIcon } from "./IssueLabels";
import { UntrustedMarkdown } from "./Markdown";
import { Pill } from "./Pill";
import { Segmented } from "./Segmented";
import { Skeleton } from "./Skeleton";

/** How long typing in the search box has to pause before GitHub is asked, in milliseconds. */
const PAUSE_MS = 450;

/** How many skeleton rows hold the list's room while GitHub is asked: more than fit, cut off. */
const SKELETON_ROWS = 8;

/**
 * A repository's GitHub issues, opened from its row in the sidebar or the keyboard: the
 * filters and the list on one side, the issue picked on the other, and a way to start a task
 * on it. Anyone can write an issue: what it says is drawn as GitHub draws it, with only the
 * HTML GitHub allows, narrowed further, nothing run or loaded, and its source a press away.
 */
export function IssuesDialog() {
    const target = useStore((state) => state.issuesOf);
    if (target === null) {
        return null;
    }
    // A key per repository and issue asked for, so one's list never shows under another's name.
    return <Issues key={`${target.project}#${target.issue ?? ""}`} target={target} />;
}

function Issues({ target }: { target: IssuesTarget }) {
    const words = useWords();
    const { project } = target;
    const showIssues = useStore((state) => state.showIssues);
    const startFromIssue = useStore((state) => state.startFromIssue);
    const [filter, setFilter] = useState<IssueFilter>(FIRST_FILTER);
    const [typed, setTyped] = useState("");
    const [picked, setPicked] = useState<number | null>(target.issue);
    const { list, reading, read } = useIssueList(project, filter);
    const detail = useIssueDetail(project, picked);
    // GitHub is asked for the words once typing pauses; the list holds back meanwhile.
    useEffect(() => {
        // The same words keep the same filter: a new one would ask GitHub again.
        const settle = () =>
            setFilter((now) => (now.search === typed ? now : { ...now, search: typed }));
        const timer = setTimeout(settle, PAUSE_MS);
        return () => clearTimeout(timer);
    }, [typed]);
    const shown = list ? shownIssues(list.issues, typed) : [];
    // Words typed are sent to GitHub once typing pauses: while it is asked or about to be, the
    // list does not say that none matches.
    const rows = issueRowsShown(list, shown.length, reading || typed !== filter.search);
    const asking = issuesAsking(list, reading);
    const chosen = pickedIssue(picked, shown, detail);
    const start = () => chosen && startFromIssue(project, chosen);
    return (
        <Dialog
            title={`Issues of ${project}`}
            icon={<IssuePaths />}
            iconTone="moss"
            badge={<ListedCount list={list} filter={filter} reading={reading} />}
            // While GitHub is asked again the list stays as it is, never dimmed: this says so.
            {...(asking === null ? {} : { subtitle: asking })}
            headActions={
                <IconButton label="Refresh" onClick={read}>
                    <ReloadIcon />
                </IconButton>
            }
            size="wide"
            fixedHeight={true}
            panes={true}
            closeOnBackdrop={issuesCloseBeside(filter, typed)}
            onClose={() => showIssues(null)}
            aside={
                <p className="issues-start-said">
                    Opens {words.startTask} with the issue's prompt filled in, to read before
                    sending
                </p>
            }
            actions={<StartButton chosen={chosen} onStart={start} />}
        >
            <div className="issues-main">
                <section className="issues-side" aria-label="Issues">
                    <Filters
                        filter={filter}
                        onFilter={setFilter}
                        typed={typed}
                        onTyped={setTyped}
                    />
                    <IssueRows
                        project={project}
                        list={list}
                        rows={rows}
                        shown={shown}
                        reading={reading}
                        picked={picked}
                        onPick={setPicked}
                    />
                </section>
                <section className="issues-detail" aria-live="polite">
                    <IssueShown picked={picked} chosen={chosen} detail={detail} />
                </section>
            </div>
        </Dialog>
    );
}

/**
 * How many issues the filter picks, beside the heading: "6 open", or "230 open" past the most
 * the list holds; "50+ open" when GitHub could not say. A skeleton in its place until GitHub
 * first answers.
 */
function ListedCount(props: { list: IssueList | null; filter: IssueFilter; reading: boolean }) {
    const { list, filter } = props;
    if (list === null && props.reading) {
        return (
            <span className="issues-count">
                <Skeleton width="6ch" />
            </span>
        );
    }
    if (list === null || list.unavailable !== null) {
        return null;
    }
    return (
        <span className="issues-count">
            {issueCount(list, filter.limit)} {filter.state}
        </span>
    );
}

/**
 * What starts a task on the issue picked: it opens the new-task view with the issue's prompt
 * filled in, for the user to read and send, so it ends with an ellipsis. Enter does not press
 * it, so it shows no key.
 */
function StartButton(props: { chosen: Pick<Issue, "number"> | null; onStart(): void }) {
    const words = useWords();
    const { chosen } = props;
    return (
        <button
            type="button"
            className="button button-primary"
            disabled={chosen === null}
            title={
                chosen
                    ? `Opens ${words.startTask} with a prompt about #${chosen.number}, for you to read and send`
                    : "Pick an issue first"
            }
            onClick={props.onStart}
        >
            {chosen
                ? `Start a ${words.terms.task} on #${chosen.number}…`
                : `Start a ${words.terms.task}…`}
        </button>
    );
}

/** The issue the buttons act on: the one picked, as the list or its own reading has it. */
function pickedIssue(
    picked: number | null,
    shown: Issue[],
    detail: IssueRead,
): Pick<Issue, "number" | "title" | "url"> | null {
    if (picked === null) {
        return null;
    }
    const read = typeof detail === "object" && detail !== null ? detail : null;
    return read ?? shown.find((issue) => issue.number === picked) ?? null;
}

interface FiltersProps {
    filter: IssueFilter;
    onFilter(filter: IssueFilter): void;
    typed: string;
    onTyped(typed: string): void;
}

/** Words to look for, whose issues, and open or closed ones. */
function Filters({ filter, onFilter, typed, onTyped }: FiltersProps) {
    return (
        <div className="issues-filters">
            <FindBox
                label="Find an issue"
                placeholder="label:bug login"
                value={typed}
                onChange={onTyped}
            />
            <div className="issues-choices">
                <Segmented
                    label="Whose issues"
                    value={filter.who}
                    onChange={(who) => onFilter({ ...filter, who: who as IssueFilter["who"] })}
                    options={WHO_CHOICES}
                />
                <Segmented
                    label="Open or closed"
                    value={filter.state}
                    onChange={(state) =>
                        onFilter({ ...filter, state: state as IssueFilter["state"] })
                    }
                    options={STATE_CHOICES}
                />
            </div>
        </div>
    );
}

interface RowsProps {
    project: string;
    list: IssueList | null;
    /** What the list shows (`issueRowsShown`). */
    rows: IssueRowsShown;
    shown: Issue[];
    reading: boolean;
    picked: number | null;
    onPick(number: number): void;
}

/**
 * The issues listed, each its state, its title and what it is about on a line under it. While
 * GitHub is asked and nothing it gave matches yet, skeleton rows as tall as issue rows stand in
 * the list's place, so that the issues take it without anything popping in.
 */
function IssueRows({ project, list, rows, shown, reading, picked, onPick }: RowsProps) {
    const repository = useStore((state) => state.projects.find((one) => one.name === project));
    if (rows === "reading") {
        return <SkeletonRows />;
    }
    if (list === null) {
        return <p className="issues-note" />;
    }
    if (list.unavailable !== null) {
        return <p className="issues-note">No issues can be listed here: {list.unavailable}</p>;
    }
    const beyond = issuesBeyond(list);
    return (
        <>
            {rows === "none" && <p className="issues-note">No issue matches.</p>}
            <ul className="issues-list" aria-busy={reading}>
                {shown.map((issue) => (
                    <IssueRow
                        key={issue.number}
                        issue={issue}
                        current={issue.number === picked}
                        tasks={issueTasks(repository, issue.number)}
                        onPick={onPick}
                    />
                ))}
            </ul>
            {beyond !== null && <p className="issues-note issues-beyond">{beyond}</p>}
        </>
    );
}

/** Rows as tall as an issue's, with a label, in the list's place while GitHub is asked. */
function SkeletonRows() {
    return (
        <ul className="issues-list issues-list-skeleton" aria-busy={true}>
            {Array.from({ length: SKELETON_ROWS }, (_, at) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: the rows are alike and never move.
                <li key={at} className="issue-item" aria-hidden="true">
                    <span className="issue-row">
                        <Skeleton className="issue-state-icon skeleton-dot" />
                        <span className="issue-row-text">
                            <span className="issue-row-title">
                                <Skeleton width={skeletonWidth(at, 62, 9)} />
                            </span>
                            <span className="issue-row-line">
                                <Skeleton width="4ch" />
                                <Pill>
                                    <Skeleton width={skeletonWidth(at, 4, 1, "ch")} />
                                </Pill>
                                <Skeleton width={skeletonWidth(at, 30, 8)} />
                            </span>
                        </span>
                    </span>
                </li>
            ))}
        </ul>
    );
}

interface RowProps {
    issue: Issue;
    current: boolean;
    /** The tasks started for it, which its row names and opens. */
    tasks: Task[];
    onPick(number: number): void;
}

/** One issue of the list: picking it shows it whole; a task started for it is a press away. */
function IssueRow({ issue, current, tasks, onPick }: RowProps) {
    return (
        <li className="issue-item" data-current={current || undefined}>
            <button
                type="button"
                className="issue-row"
                aria-current={current}
                onClick={() => onPick(issue.number)}
            >
                <IssueStateIcon state={issue.state} />
                <span className="issue-row-text">
                    <span className="issue-row-title">{issue.title}</span>
                    <IssueRowLine issue={issue} className="issue-row-line" />
                </span>
            </button>
            {tasks.map((task) => (
                <IssueTask key={task.id} task={task} />
            ))}
        </li>
    );
}

/** A task started for an issue, by its name: pressing it opens the task's first session. */
function IssueTask({ task }: { task: Task }) {
    const words = useWords();
    const open = useStore((state) => state.open);
    const showIssues = useStore((state) => state.showIssues);
    const first = task.sessions[0];
    const has = `Has a ${words.terms.task}: ${task.name}`;
    if (first === undefined) {
        return (
            <span className="issue-task" title={has}>
                {task.name}
            </span>
        );
    }
    return (
        <button
            type="button"
            className="issue-task"
            title={`${has}. Press to open it.`}
            onClick={() => {
                showIssues(null);
                void open(api, first.id);
            }}
        >
            {task.name}
        </button>
    );
}

/** The issue picked, read whole, or why it is not shown yet. */
function IssueShown(props: {
    picked: number | null;
    chosen: Pick<Issue, "url"> | null;
    detail: IssueRead;
}) {
    const { picked, chosen, detail } = props;
    if (picked === null) {
        return <p className="issues-note">Pick an issue to read it here.</p>;
    }
    // Until it is read, or where it cannot be, the list's address still opens it on GitHub.
    if (detail === null || typeof detail === "string") {
        return (
            <div className="issue-unread">
                <p className="issues-note">
                    {detail === null
                        ? `Reading #${picked}…`
                        : `#${picked} could not be read: ${detail}`}
                </p>
                {chosen && <GitHubLink url={chosen.url} />}
            </div>
        );
    }
    // A key per issue, so each one opens formatted, whatever the one before was shown as.
    return <IssueText key={detail.number} detail={detail} />;
}

/**
 * What an issue and its comments say: drawn as GitHub draws it, or as the text it is, which is
 * what an agent reads. When drawing it leaves anything out, it says so.
 */
function IssueText({ detail }: { detail: IssueDetail }) {
    const [source, setSource] = useState(false);
    const leftOut = useMemo(() => issueLeavesOut(detail), [detail]);
    return (
        <article className="issue-detail">
            <IssueHead detail={detail} />
            <TextChoice source={source} onSource={setSource} />
            {leftOut && !source && (
                <p className="issue-left-out">
                    Parts of this issue are not shown here; Show source shows the whole text.
                </p>
            )}
            <div className="issue-body">
                {detail.body.trim() === "" ? (
                    <p className="issues-note">It says nothing more.</p>
                ) : (
                    <Said text={detail.body} source={source} />
                )}
            </div>
            {detail.comments.length > 0 && (
                <section className="issue-comments" aria-label="Comments">
                    <h4 className="issue-comments-said">Comments</h4>
                    {detail.comments.map((comment, index) => (
                        // Comments have no id of their own here; their order never changes.
                        // biome-ignore lint/suspicious/noArrayIndexKey: oldest first, only added to
                        <IssueCommentShown key={index} comment={comment} source={source} />
                    ))}
                </section>
            )}
        </article>
    );
}

/**
 * How the issue's text is shown: formatted, as GitHub draws it, or as written, which is what an
 * agent reads. Over the text, at its right.
 */
function TextChoice({ source, onSource }: { source: boolean; onSource(source: boolean): void }) {
    return (
        <div className="issue-text-choice">
            <Segmented
                label="Issue text"
                value={source ? "source" : "formatted"}
                onChange={(chosen) => onSource(chosen === "source")}
                options={[
                    [
                        "formatted",
                        <span key="formatted" title="Shows the issue formatted, as GitHub would">
                            Show formatted
                        </span>,
                    ],
                    [
                        "source",
                        <span
                            key="source"
                            title="Shows what the issue says as written, which is what an agent reads"
                        >
                            Show source
                        </span>,
                    ],
                ]}
            />
        </div>
    );
}

/**
 * An issue's title, then its state, number and labels, who opened it and when, when it changed
 * and whom it is assigned to, with a way to open it on GitHub.
 */
function IssueHead({ detail }: { detail: IssueDetail }) {
    const now = Date.now() / 1000;
    const changed = ageOf(detail.updated_at, now);
    const open = detail.state === "open";
    return (
        <header className="issue-detail-head">
            <h3 className="issue-detail-title">{detail.title}</h3>
            <div className="issue-detail-line">
                {open ? (
                    <Pill tone="moss" dot={true}>
                        Open
                    </Pill>
                ) : (
                    <Pill dot={true}>Closed</Pill>
                )}
                <span className="mono">#{detail.number}</span>
                <IssueLabels labels={detail.labels} />
                <span>{issueOpened(detail, now)}</span>
                {changed && <span>· changed {changed}</span>}
                {detail.assignees.length > 0 && (
                    <span>· assigned to {detail.assignees.join(", ")}</span>
                )}
                <span className="issue-detail-links">
                    <GitHubLink url={detail.url} />
                </span>
            </div>
        </header>
    );
}

/** Opens an issue on GitHub, in the browser. */
function GitHubLink({ url }: { url: string }) {
    const report = useStore((state) => state.report);
    return (
        <button
            type="button"
            className="issue-link"
            title={`Opens ${url}`}
            onClick={() => api.openLink(url).catch(report)}
        >
            On GitHub
            <svg viewBox="0 0 16 16" aria-hidden="true">
                <OpenOutIcon />
            </svg>
        </button>
    );
}

/**
 * One comment: its author as a letter (never a picture, which would be loaded from GitHub), who
 * and when, and what it says. One GitHub hides stays where it was, as one quiet dashed line:
 * who, when, and why it is hidden, never its words.
 */
function IssueCommentShown({ comment, source }: { comment: IssueComment; source: boolean }) {
    const now = Date.now() / 1000;
    const author = comment.author || "A deleted account";
    const when = ageOf(comment.created_at, now) ?? comment.created_at;
    const hidden = comment.hidden !== null;
    return (
        <section
            className="issue-comment"
            aria-label={`Comment by ${comment.author || "a deleted account"}`}
        >
            <span className="issue-avatar" data-hidden={hidden || undefined} aria-hidden="true">
                {authorLetter(comment.author)}
            </span>
            {hidden ? (
                <p className="issue-comment-hidden">
                    <b>{author}</b> · {when} · Hidden on GitHub as {comment.hidden}
                </p>
            ) : (
                <div className="issue-comment-said">
                    <p className="issue-comment-head">
                        <b>{author}</b> · {when}
                    </p>
                    <Said text={comment.body} source={source} />
                </div>
            )}
        </section>
    );
}

/** What an issue or a comment says: formatted, or as the text it is. */
function Said({ text, source }: { text: string; source: boolean }) {
    return source ? <pre className="issue-source">{text}</pre> : <UntrustedMarkdown text={text} />;
}

/** The list for `filter`, while it is read again, and a way to read it again. */
function useIssueList(project: string, filter: IssueFilter) {
    const report = useStore((state) => state.report);
    const [list, setList] = useState<IssueList | null>(null);
    const [reading, setReading] = useState(true);
    const [asked, setAsked] = useState(0);
    // biome-ignore lint/correctness/useExhaustiveDependencies: asked exists to trigger a re-read
    useEffect(() => {
        let current = true;
        setReading(true);
        api.projectIssues(project, filter)
            .then((read) => current && setList(read))
            .catch((error: unknown) => current && report(error))
            .finally(() => current && setReading(false));
        return () => {
            current = false;
        };
    }, [project, filter, asked, report]);
    return { list, reading, read: () => setAsked((count) => count + 1) };
}

/** An issue read whole, why it could not be, or `null` while it is read. */
type IssueRead = IssueDetail | string | null;

/** Issue `number` read whole, read again when another is picked. */
function useIssueDetail(project: string, number: number | null): IssueRead {
    const [detail, setDetail] = useState<IssueRead>(null);
    useEffect(() => {
        setDetail(null);
        if (number === null) {
            return;
        }
        let current = true;
        api.projectIssue(project, number)
            .then((read) => current && setDetail(read))
            .catch((error: unknown) => current && setDetail(problemOf(error)));
        return () => {
            current = false;
        };
    }, [project, number]);
    return detail;
}
