import { useEffect, useMemo, useRef, useState } from "react";
import { api } from "../api";
import type {
    Issue,
    IssueComment,
    IssueDetail,
    IssueFilter,
    IssueList,
    IssueRef,
    IssueSource,
    Task,
} from "../api/types";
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
    issueRef,
    issueRowsShown,
    issuesAsking,
    issuesBeyond,
    issuesCloseBeside,
    issueTasks,
    jiraSiteOf,
    keptListed,
    type ListRead,
    refSaid,
    STATE_CHOICES,
    searchHint,
    shownIssues,
    trackerIssueOf,
    trackerWords,
    unsearchedFilter,
    unsearchedRead,
    whoChoices,
} from "../issues";
import { skeletonWidth } from "../skeleton";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { capitalized } from "../wording";
import { Dialog } from "./Dialog";
import { FindBox } from "./FindBox";
import { IconButton, OpenOutIcon, ReloadIcon } from "./IconButton";
import { IssueLabels, IssuePaths, IssueRowLine, IssueStateIcon } from "./IssueLabels";
import { SourceForm, SourceLine, useIssueSource } from "./IssueSource";
import { UntrustedMarkdown } from "./Markdown";
import { Pill } from "./Pill";
import { Segmented } from "./Segmented";
import { Skeleton } from "./Skeleton";
import { SignInButton } from "./TrackerSignIn";

/** How long typing in the search box has to pause before the source is asked, in milliseconds. */
const PAUSE_MS = 450;

/** How many skeleton rows hold the list's room while the source is asked: more than fit, cut off. */
const SKELETON_ROWS = 8;

/**
 * A repository's issues, from where it keeps them (GitHub, a Linear team or a Jira project),
 * opened from its row in the sidebar or the keyboard: the filters and the list on one side, the
 * issue picked on the other, and a way to start a task on it. Anyone can write an issue: what it
 * says is drawn as GitHub draws it, with only the HTML GitHub allows, narrowed further, nothing
 * run or loaded, and its source a press away. Where the issues come from is changed here too:
 * the list then starts again, on the new source.
 */
export function IssuesDialog() {
    const target = useStore((state) => state.issuesOf);
    // Each change of source starts the view again, on that source, with nothing picked. It
    // holds for this opening alone: another, even of the same repository, starts as asked.
    const [changed, setChanged] = useState<SourceChanged | null>(null);
    if (target === null) {
        return null;
    }
    const now = changed?.target === target ? changed : null;
    const first = now === null ? target : { ...target, issue: null };
    // A key per repository and issue asked for, so one's list never shows under another's name.
    return (
        <Issues
            key={`${target.project}#${target.issue ?? ""}#${now?.count ?? 0}`}
            target={first}
            known={now?.source ?? null}
            onSource={(source) => setChanged({ target, count: (now?.count ?? 0) + 1, source })}
        />
    );
}

/** The sources set in one opening of the Issues view: how many, and the last. */
interface SourceChanged {
    /** The opening they were set in, as the store holds it. */
    target: IssuesTarget;
    count: number;
    source: IssueSource;
}

interface IssuesProps {
    target: IssuesTarget;
    /** The source just set here, which the view starts again on; `null` to read it. */
    known: IssueSource | null;
    /** Called with the source set here, once the core took it. */
    onSource(source: IssueSource): void;
}

function Issues({ target, known, onSource }: IssuesProps) {
    const words = useWords();
    const { project } = target;
    const showIssues = useStore((state) => state.showIssues);
    const startFromIssue = useStore((state) => state.startFromIssue);
    const [filter, setFilter] = useState<IssueFilter>(FIRST_FILTER);
    const [typed, setTyped] = useState("");
    const [picked, setPicked] = useState<IssueRef | null>(target.issue);
    const [choosing, setChoosing] = useState(false);
    const { list, reading, read } = useIssueList(project, filter, typed);
    const told = useIssueSource(project, known);
    // What the list says it was asked from, else what was read of the repository.
    const source = list?.source ?? told.source;
    const { detail, readAgain } = useIssueDetail(project, picked);
    // The source is asked for the words once typing pauses; the list holds back meanwhile.
    useEffect(() => {
        // The same words keep the same filter: a new one would ask the source again.
        const settle = () =>
            setFilter((now) => (now.search === typed ? now : { ...now, search: typed }));
        const timer = setTimeout(settle, PAUSE_MS);
        return () => clearTimeout(timer);
    }, [typed]);
    const shown = list ? shownIssues(list.issues, typed, jiraSiteOf(source)) : [];
    // Words typed are sent to the source once typing pauses: while it is asked or about to be, the
    // list does not say that none matches.
    const rows = issueRowsShown(list, shown.length, reading || typed !== filter.search);
    const asking = issuesAsking(list, reading, source);
    const chosen = pickedIssue(picked, shown, detail);
    // An issue is started on once it is known where it is from, which its link records.
    const start = () => chosen && source && startFromIssue(project, chosen, source);
    return (
        <Dialog
            title={`Issues of ${project}`}
            icon={<IssuePaths />}
            iconTone="moss"
            badge={<ListedCount list={list} filter={filter} reading={reading} />}
            // While the source is asked again the list stays as it is, never dimmed: this says so.
            {...(asking === null ? {} : { subtitle: asking })}
            headActions={
                <IconButton label="Refresh" onClick={read}>
                    <ReloadIcon />
                </IconButton>
            }
            size="wide"
            fixedHeight={true}
            panes={true}
            closeOnBackdrop={!choosing && issuesCloseBeside(filter, typed)}
            onClose={() => showIssues(null)}
            aside={
                <p className="issues-start-said">
                    Opens {words.startTask} with the issue's prompt filled in, to read before
                    sending
                </p>
            }
            actions={
                <StartButton chosen={chosen && source && { chosen, source }} onStart={start} />
            }
        >
            <div className="issues-main">
                <section className="issues-side" aria-label="Issues">
                    <SourceLine
                        told={told}
                        choosing={choosing}
                        onChoose={() => setChoosing(true)}
                    />
                    <Filters
                        source={source}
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
                        onPick={(ref) => {
                            setPicked(ref);
                            setChoosing(false);
                        }}
                        onSignedIn={() => {
                            read();
                            readAgain();
                        }}
                    />
                </section>
                <section className="issues-detail" aria-live="polite">
                    {choosing ? (
                        <SourceForm
                            project={project}
                            source={told.source}
                            onCancel={() => setChoosing(false)}
                            onSet={onSource}
                        />
                    ) : (
                        <IssueShown
                            picked={picked}
                            chosen={chosen}
                            detail={detail}
                            source={source}
                        />
                    )}
                </section>
            </div>
        </Dialog>
    );
}

/**
 * How many issues the filter picks, beside the heading: "6 open", or "230 open" past the most
 * the list holds; "50+ open" when the source could not say. A skeleton in its place until the
 * source first answers.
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

/** An issue picked, and the source it was listed from. */
interface ChosenIssue {
    chosen: Picked;
    source: IssueSource;
}

/**
 * What starts a task on the issue picked: it opens the new-task view with the issue's prompt
 * filled in, for the user to read and send, so it ends with an ellipsis. Enter does not press
 * it, so it shows no key.
 */
function StartButton(props: { chosen: ChosenIssue | null; onStart(): void }) {
    const words = useWords();
    const named = props.chosen && refSaid(issueRef(props.chosen.chosen));
    return (
        <button
            type="button"
            className="button button-primary"
            disabled={named === null}
            title={
                named
                    ? `Opens ${words.startTask} with a prompt about ${named}, for you to read and send`
                    : "Pick an issue first"
            }
            onClick={props.onStart}
        >
            {named ? `Start a ${words.terms.task} on ${named}…` : `Start a ${words.terms.task}…`}
        </button>
    );
}

/** An issue as the buttons act on it. */
type Picked = Pick<Issue, "number" | "key" | "title" | "url">;

/** The issue the buttons act on: the one picked, as the list or its own reading has it. */
function pickedIssue(picked: IssueRef | null, shown: Issue[], detail: IssueRead): Picked | null {
    if (picked === null) {
        return null;
    }
    const read = typeof detail === "object" && detail !== null ? detail : null;
    return read ?? shown.find((issue) => issueRef(issue) === picked) ?? null;
}

interface FiltersProps {
    /** Where the issues are from, which says whose can be asked for; `null` while unknown. */
    source: IssueSource | null;
    filter: IssueFilter;
    onFilter(filter: IssueFilter): void;
    typed: string;
    onTyped(typed: string): void;
}

/**
 * Words to look for, whose issues, and open or closed ones. Whose issues can be asked for
 * depends on the source: until it is known, a skeleton holds the choice's room.
 */
function Filters({ source, filter, onFilter, typed, onTyped }: FiltersProps) {
    return (
        <div className="issues-filters">
            <FindBox
                label="Find an issue"
                placeholder={searchHint(source)}
                value={typed}
                onChange={onTyped}
            />
            <div className="issues-choices">
                {source === null ? (
                    <Skeleton className="issues-who-skeleton" />
                ) : (
                    <Segmented
                        label="Whose issues"
                        value={filter.who}
                        onChange={(who) => onFilter({ ...filter, who: who as IssueFilter["who"] })}
                        options={whoChoices(source)}
                    />
                )}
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
    picked: IssueRef | null;
    onPick(ref: IssueRef): void;
    /** Called once signed in to the tracker the list asked for, to list again. */
    onSignedIn(): void;
}

/**
 * The issues listed, each its state, its title and what it is about on a line under it. While
 * the source is asked and nothing it gave matches yet, skeleton rows as tall as issue rows stand
 * in the list's place, so that the issues take it without anything popping in. Where none can
 * be listed for want of a sign-in, a way to sign in stands under why.
 */
function IssueRows(props: RowsProps) {
    const { project, list, rows, shown, reading, picked, onPick } = props;
    const repository = useStore((state) => state.projects.find((one) => one.name === project));
    if (rows === "reading") {
        return <SkeletonRows />;
    }
    if (list === null) {
        return <p className="issues-note" />;
    }
    if (list.unavailable !== null) {
        return <Unlisted list={list} onSignedIn={props.onSignedIn} />;
    }
    const beyond = issuesBeyond(list);
    return (
        <>
            {rows === "none" && <p className="issues-note">No issue matches.</p>}
            <ul className="issues-list" aria-busy={reading}>
                {shown.map((issue) => (
                    <IssueRow
                        key={refSaid(issueRef(issue))}
                        issue={issue}
                        current={issueRef(issue) === picked}
                        tasks={issueTasks(repository, issueRef(issue))}
                        onPick={onPick}
                    />
                ))}
            </ul>
            {beyond !== null && <p className="issues-note issues-beyond">{beyond}</p>}
        </>
    );
}

/** Why no issues can be listed, with a way to sign in where that is why. */
function Unlisted({ list, onSignedIn }: { list: IssueList; onSignedIn(): void }) {
    return (
        <div className="issues-unlisted">
            <p className="issues-note">No issues can be listed here: {list.unavailable}</p>
            {list.sign_in !== null && (
                <SignInButton tracker={list.sign_in} onSignedIn={onSignedIn} primary={true} />
            )}
        </div>
    );
}

/** Rows as tall as an issue's, with a label, in the list's place while the source is asked. */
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
    onPick(ref: IssueRef): void;
}

/**
 * One issue of the list: picking it shows it whole; a task started for it is a press away. The
 * tasks take a line of their own under the issue, never room beside it: beside it, a few long
 * names left the title a word's width and as tall as the list.
 */
function IssueRow({ issue, current, tasks, onPick }: RowProps) {
    return (
        <li className="issue-item" data-current={current || undefined}>
            <button
                type="button"
                className="issue-row"
                aria-current={current}
                onClick={() => onPick(issueRef(issue))}
            >
                <IssueStateIcon state={issue.state} />
                <span className="issue-row-text">
                    <span className="issue-row-title">{issue.title}</span>
                    <IssueRowLine issue={issue} className="issue-row-line" />
                </span>
            </button>
            {tasks.length > 0 && <IssueTasks tasks={tasks} />}
        </li>
    );
}

/**
 * The tasks started for an issue, led by a word that says they are tasks: by their names alone,
 * in outlines, they read as the issue's labels.
 */
function IssueTasks({ tasks }: { tasks: Task[] }) {
    const words = useWords();
    const said = tasks.length === 1 ? words.terms.task : words.terms.tasks;
    return (
        <div className="issue-tasks">
            <span className="issue-tasks-said">{capitalized(said)}</span>
            {tasks.map((task) => (
                <IssueTask key={task.id} task={task} />
            ))}
        </div>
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

/**
 * Where an issue is, by name: its tracker's for one with a key listed from a tracker, else
 * GitHub, as for one picked before the source is known.
 */
function issueHome(issue: Pick<Issue, "key">, source: IssueSource | null): string {
    const tracked = source && trackerIssueOf(issue, source);
    return trackerWords(tracked?.tracker ?? null);
}

/** The issue picked, read whole, or why it is not shown yet. */
function IssueShown(props: {
    picked: IssueRef | null;
    chosen: Pick<Issue, "key" | "url"> | null;
    detail: IssueRead;
    source: IssueSource | null;
}) {
    const { picked, chosen, detail, source } = props;
    if (picked === null) {
        return <p className="issues-note">Pick an issue to read it here.</p>;
    }
    // Until it is read, or where it cannot be, the list's address still opens it where it is.
    if (detail === null || typeof detail === "string") {
        const named = refSaid(picked);
        return (
            <div className="issue-unread">
                <p className="issues-note">
                    {detail === null
                        ? `Reading ${named}…`
                        : `${named} could not be read: ${detail}`}
                </p>
                {chosen && <IssueLink url={chosen.url} home={issueHome(chosen, source)} />}
            </div>
        );
    }
    // A key per issue, so each one opens formatted, whatever the one before was shown as.
    return (
        <IssueText
            key={refSaid(issueRef(detail))}
            detail={detail}
            home={issueHome(detail, source)}
        />
    );
}

/**
 * What an issue and its comments say: drawn as GitHub draws it, or as the text it is, which is
 * what an agent reads. When drawing it leaves anything out, it says so. `home` is where it is:
 * GitHub, Linear or Jira.
 */
function IssueText({ detail, home }: { detail: IssueDetail; home: string }) {
    const [source, setSource] = useState(false);
    const leftOut = useMemo(() => issueLeavesOut(detail), [detail]);
    return (
        <article className="issue-detail">
            <IssueHead detail={detail} home={home} />
            <TextChoice source={source} onSource={setSource} home={home} />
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
function TextChoice(props: { source: boolean; onSource(source: boolean): void; home: string }) {
    const { source, onSource, home } = props;
    return (
        <div className="issue-text-choice">
            <Segmented
                label="Issue text"
                value={source ? "source" : "formatted"}
                onChange={(chosen) => onSource(chosen === "source")}
                options={[
                    [
                        "formatted",
                        <span key="formatted" title={`Shows the issue formatted, as ${home} would`}>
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
 * An issue's title, then its state, number or key and labels, who opened it and when, when it
 * changed and whom it is assigned to, with a way to open it where it is (`home`).
 */
function IssueHead({ detail, home }: { detail: IssueDetail; home: string }) {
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
                <span className="mono">{refSaid(issueRef(detail))}</span>
                <IssueLabels labels={detail.labels} />
                <span>{issueOpened(detail, now)}</span>
                {changed && <span>· changed {changed}</span>}
                {detail.assignees.length > 0 && (
                    <span>· assigned to {detail.assignees.join(", ")}</span>
                )}
                <span className="issue-detail-links">
                    <IssueLink url={detail.url} home={home} />
                </span>
            </div>
        </header>
    );
}

/** Opens an issue where it is (`home`: GitHub, Linear or Jira), in the browser. */
function IssueLink({ url, home }: { url: string; home: string }) {
    const report = useStore((state) => state.report);
    return (
        <button
            type="button"
            className="issue-link"
            title={`Opens ${url}`}
            onClick={() => api.openLink(url).catch(report)}
        >
            On {home}
            <svg viewBox="0 0 16 16" aria-hidden="true">
                <OpenOutIcon />
            </svg>
        </button>
    );
}

/**
 * One comment: its author as a letter (never a picture, which would be loaded from afar), who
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

/** What the Issues view read: the source's last answer, and the list kept for no words. */
interface ListsRead {
    answer: ListRead | null;
    unsearched: ListRead | null;
}

/**
 * The list for `filter`, and, read beside it under `bare`, the list for no words: `null` where
 * it is not asked for, or could not be read. Both answers come together; a failure of the list
 * for `filter` is thrown, of the other not.
 */
function issueLists(
    project: string,
    filter: IssueFilter,
    bare: IssueFilter | null,
): Promise<[IssueList, IssueList | null]> {
    const none = bare && api.projectIssues(project, bare).catch(() => null);
    return Promise.all([api.projectIssues(project, filter), none]);
}

/**
 * The list for `filter`, while it is read again, and a way to read it again. The list is the
 * source's last answer, kept with the filter it was read under, together with the issues of the
 * last list read for no words that hold every word `typed` and that the answer left out
 * (`keptListed`): a source matches words its own way, and the list never shows fewer than the
 * window's own match. So words typed are read with the list for no words beside them, for the
 * same issues, whenever none is kept for those, or the view was asked to read again (Refresh,
 * a sign-in), as what was kept may be out of date; the two answers are taken together, so the
 * list never shows one without the other, and it is read until both are in. Where the list for
 * no words cannot be read, what was kept stays.
 */
function useIssueList(project: string, filter: IssueFilter, typed: string) {
    const report = useStore((state) => state.report);
    const [lists, setLists] = useState<ListsRead>({ answer: null, unsearched: null });
    // The list kept for no words, and the reading asked (`asked`) it was read in.
    const kept = useRef<{ read: ListRead; asked: number } | null>(null);
    const [reading, setReading] = useState(true);
    const [asked, setAsked] = useState(0);
    useEffect(() => {
        let current = true;
        const before = kept.current;
        const bare = unsearchedFilter(filter, before?.asked === asked ? before.read : null);
        const took = ([list, none]: [IssueList, IssueList | null]) => {
            const unsearched = unsearchedRead(filter, list, bare, none);
            if (unsearched !== null) {
                kept.current = { read: unsearched, asked };
            }
            setLists({ answer: { filter, list }, unsearched: kept.current?.read ?? null });
        };
        setReading(true);
        issueLists(project, filter, bare)
            .then((read) => current && took(read))
            .catch((error: unknown) => current && report(error))
            .finally(() => current && setReading(false));
        return () => {
            current = false;
        };
    }, [project, filter, asked, report]);
    const { answer, unsearched } = lists;
    const list = useMemo(
        () => answer && keptListed(answer.list, unsearched, answer.filter, typed),
        [answer, unsearched, typed],
    );
    return { list, reading, read: () => setAsked((count) => count + 1) };
}

/** An issue read whole, why it could not be, or `null` while it is read. */
type IssueRead = IssueDetail | string | null;

/**
 * Issue `ref` (GitHub's number or a tracker's key) read whole, again when another is picked,
 * and when asked to, as once signed in to its tracker.
 */
function useIssueDetail(project: string, ref: IssueRef | null) {
    const [detail, setDetail] = useState<IssueRead>(null);
    const [asked, setAsked] = useState(0);
    // biome-ignore lint/correctness/useExhaustiveDependencies: asked exists to trigger a re-read
    useEffect(() => {
        setDetail(null);
        if (ref === null) {
            return;
        }
        let current = true;
        api.projectIssue(project, ref)
            .then((read) => current && setDetail(read))
            .catch((error: unknown) => current && setDetail(problemOf(error)));
        return () => {
            current = false;
        };
    }, [project, ref, asked]);
    return { detail, readAgain: () => setAsked((count) => count + 1) };
}
