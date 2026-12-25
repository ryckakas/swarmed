import { type ReactNode, useEffect, useLayoutEffect, useState } from "react";
import { api } from "../api";
import type { PublishHook, PullDraft, Task, Unpublished } from "../api/types";
import { problemOf } from "../branchPrefix";
import { linkFailuresSaid, linkRefusedSaid, linkSiblingsSaid, openSiblingPulls } from "../groups";
import {
    type BranchNotice,
    branchesSaid,
    branchNotice,
    nextStep,
    stepFolded,
    type UnpublishedReading,
    unpublishedSummary,
    unreadableSaid,
} from "../publish";
import { foldedSaid, usersUnderWay } from "../publishHooks";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { capitalized, type Words, withArticle } from "../wording";
import { OutcomeIcon } from "./Checks";
import { FoldBody, FoldButton, usePanelFolded } from "./PanelFold";
import { PublishHooks, useHookRuns } from "./PublishHook";
import { Skeleton } from "./Skeleton";

interface Props {
    project: string;
    task: Task;
    /** What stands at the end of the line saying what is left, such as comparing the task. */
    aside?: ReactNode;
}

/**
 * What has not left the task's worktree, read again whenever its files may have changed. What
 * was read last stands while it is read again; a worktree that cannot be read is said so.
 */
function useUnpublished(project: string, task: Task, version: number): UnpublishedReading {
    const [reading, setReading] = useState<UnpublishedReading>({ kind: "unread" });
    // biome-ignore lint/correctness/useExhaustiveDependencies: `version` is what asks again
    useEffect(() => {
        let current = true;
        const asked = Date.now();
        api.taskUnpublished(project, task.name).then(
            (state) => current && setReading({ kind: "read", state, asked }),
            (error: unknown) =>
                current && setReading({ kind: "unreadable", why: problemOf(error) }),
        );
        return () => {
            current = false;
        };
    }, [project, task.name, version]);
    return reading;
}

/**
 * What is left to publish, and with it how the task's hooks stand: neither is shown before the
 * other is there, or a hook's card would come under the buttons a moment later and move what is
 * below. The core is asked for the hooks once, whatever was heard of one, since another may run
 * that prints nothing; and again after events were dropped, while what is kept stands. A run that
 * held what is done by now is forgotten as that is read, before it is drawn.
 */
function useLeft(project: string, task: Task, version: number): UnpublishedReading {
    const { name, id } = task;
    const reading = useUnpublished(project, task, version);
    const readPublishHooks = useStore((state) => state.readPublishHooks);
    const noteUnpublished = useStore((state) => state.noteUnpublished);
    const asked = useStore((state) => state.publishHooks[id]?.asked ?? "not_yet");
    const runs = useHookRuns(id);
    useEffect(() => {
        if (asked !== "answered") {
            void readPublishHooks(api, { project, task: name, taskId: id });
        }
    }, [project, name, id, asked, readPublishHooks]);
    // biome-ignore lint/correctness/useExhaustiveDependencies: `runs` can come after the reading
    useLayoutEffect(() => {
        if (reading.kind === "read") {
            noteUnpublished(id, reading.state, reading.asked);
        }
    }, [reading, runs, id, noteUnpublished]);
    return reading.kind === "read" && asked === "not_yet" ? { kind: "unread" } : reading;
}

/**
 * Committing and pushing a task's work, and whether either is under way: from here, or, as its
 * hook says, from another window. Both are the store's, so the card says so however often it is
 * drawn anew.
 */
function usePublishing(project: string, task: Task) {
    const { name, id } = task;
    const publish = useStore((state) => state.publish);
    const underWay = useStore((state) => state.publishing.includes(id));
    const runs = useHookRuns(id);
    return {
        publishing: underWay || usersUnderWay(runs),
        publish: (act: PublishHook) =>
            void publish(api, { project, task: name, taskId: id }, act, false),
    };
}

/**
 * Opens a task's pull request, then, if asked, links it from each open pull request of its
 * siblings in a group; a sibling it could not be linked from is reported, with `gh`'s words.
 * Linking that fails reports only itself: the pull request is open, and is read again.
 */
async function openPull(
    opening: { project: string; task: string; draft: PullDraft; asDraft: boolean; link: boolean },
    words: Words,
    report: (problem: unknown) => void,
) {
    const { project, task, draft, asDraft, link } = opening;
    await api.taskPullCreate(project, task, draft, asDraft);
    if (!link) {
        return;
    }
    const failed = await api.taskPullLinkSiblings(project, task).then(
        (links) => linkFailuresSaid(links, words),
        (error: unknown) => linkRefusedSaid(problemOf(error), words),
    );
    if (failed !== null) {
        report(failed);
    }
}

/**
 * The way out for a task's work, one step at a time: commit what changed, push the commits,
 * open a pull request. Each is done only when its button is pressed, and a commit and a push
 * once the repository's own hook for it passed, which shows under them (`PublishHooks`). With
 * nothing beside it, as in a member's card of a group task, a line holds its room while what is
 * left is read. The next step and the hooks fold away under the line that says what is left,
 * which marks what runs or was held meanwhile (`PublishingMark`); which branch the worktree is on
 * never folds.
 */
export function Publish({ project, task, aside }: Props) {
    const words = useWords();
    const edits = useStore((state) => state.edits[task.id] ?? 0);
    const hasPull = useStore((state) => Boolean(state.pulls[task.id]));
    const loadPull = useStore((state) => state.loadPull);
    const report = useStore((state) => state.report);
    const moved = useStore((state) => state.worktreeMoved);
    // The session on screen writes the message: one of this task's, or, in a member's card, the
    // group task's, whose agent works in every member's worktree.
    const sessionId = useStore((state) => state.selectedSessionId);
    const [done, setDone] = useState(0);
    const notePublishing = useStore((state) => state.notePublishing);
    const { publishing: busy, publish } = usePublishing(project, task);
    const folded = usePanelFolded("publish", task.id);
    const reading = useLeft(project, task, edits + done);
    if (reading.kind !== "read") {
        return <PublishPending reading={reading} aside={aside} />;
    }
    const { state } = reading;
    const notice = branchNotice(state, task.branch);
    const step = nextStep(state, hasPull);
    const away = stepFolded(step, folded);
    /** Runs one step, then reads again what is left. */
    const run = (action: Promise<unknown>) => {
        notePublishing(task.id, true);
        action
            .then(() => loadPull(api, project, task.name, task.id))
            .catch(report)
            .finally(() => {
                notePublishing(task.id, false);
                setDone((count) => count + 1);
            });
    };
    return (
        <section className="publish" aria-label="Publish">
            {notice && (
                <Branches
                    notice={notice}
                    state={state}
                    task={task}
                    busy={busy}
                    onSwitch={(branch) =>
                        run(api.taskSwitch(project, task.name, branch).then(() => moved(task.id)))
                    }
                />
            )}
            <div className="publish-head">
                <p className="publish-summary">
                    {step === "done" ? (
                        unpublishedSummary(state, words)
                    ) : (
                        <FoldButton part="publish" id={task.id} what="the next step">
                            {unpublishedSummary(state, words)}
                        </FoldButton>
                    )}
                </p>
                {away && <PublishingMark task={task} />}
                {aside}
            </div>
            <FoldBody folded={away}>
                {step === "commit" && (
                    <CommitForm
                        taskId={task.id}
                        busy={busy}
                        write={() => api.taskCommitMessage(project, task.name, sessionId)}
                        onCommit={() => publish("commit")}
                    />
                )}
                {step === "push" && (
                    <button
                        type="button"
                        className="button"
                        disabled={busy}
                        title={`Pushes ${state.branch ?? task.branch} to origin`}
                        onClick={() => publish("push")}
                    >
                        {busy
                            ? `${capitalized(words.terms.pushing)}…`
                            : capitalized(words.terms.push)}
                    </button>
                )}
                {step === "pull" && (
                    <PullForm
                        project={project}
                        task={task}
                        busy={busy}
                        write={() => api.taskPullMessage(project, task.name, sessionId)}
                        onOpen={(draft, asDraft, link) =>
                            run(
                                openPull(
                                    { project, task: task.name, draft, asDraft, link },
                                    words,
                                    report,
                                ),
                            )
                        }
                    />
                )}
                <PublishHooks project={project} task={task} state={state} busy={busy} />
            </FoldBody>
        </section>
    );
}

/**
 * Beside a folded card's heading, what must not go unseen of what is folded away (`foldedSaid`):
 * a turning mark while a step of the task's is under way (`publishing`), its message is being
 * written, or a hook of its waits or runs, an agent's too; and one at rest where a hook held the
 * user's own commit or push. Else nothing.
 */
export function PublishingMark({ task }: { task: Task }) {
    const words = useWords();
    const projects = useStore((state) => state.projects);
    const publishing = useStore((state) => state.publishing.includes(task.id));
    const { writing } = useWriting(task.id);
    const runs = useHookRuns(task.id);
    const { underWay, held } = foldedSaid({ publishing, writing }, runs, projects, words);
    return (
        <>
            {underWay !== null && <FoldedMark outcome="running" said={underWay} />}
            {held !== null && <FoldedMark outcome="failed" said={held} />}
        </>
    );
}

/** One such mark: its words under the pointer, and read out. */
function FoldedMark({ outcome, said }: { outcome: "running" | "failed"; said: string }) {
    return (
        <span className="publish-mark" role="status" title={said}>
            <OutcomeIcon outcome={outcome} />
            <span className="unseen">{said}</span>
        </span>
    );
}

/** Whether a task's message is being written for the user, and the way to note that it is. */
function useWriting(taskId: number): { writing: boolean; setWriting(underWay: boolean): void } {
    const writing = useStore((state) => state.messageWriting.includes(taskId));
    const note = useStore((state) => state.noteMessageWriting);
    return { writing, setWriting: (underWay) => note(taskId, underWay) };
}

/**
 * What stands for the line that says what is left to publish before there is one to say: what
 * stands beside it, if anything does; else a bar where it will stand while it is first read, or
 * one plain line once the worktree could not be read.
 */
function PublishPending(props: {
    reading: Exclude<UnpublishedReading, { kind: "read" }>;
    aside: ReactNode;
}) {
    const { reading, aside } = props;
    const words = useWords();
    if (aside) {
        return <div className="publish-head">{aside}</div>;
    }
    if (reading.kind === "unreadable") {
        return (
            <section className="publish" aria-label="Publish">
                <p className="publish-summary">{unreadableSaid(reading.why, words)}</p>
            </section>
        );
    }
    return (
        <section className="publish" aria-label="Publish" aria-busy={true}>
            <p className="publish-summary">
                <span className="unseen">Reading what is left to publish…</span>
                <Skeleton width="12em" />
            </p>
        </section>
    );
}

interface BranchesProps {
    notice: BranchNotice;
    state: Unpublished;
    task: Task;
    busy: boolean;
    onSwitch(branch: string): void;
}

/**
 * Says which branch the worktree is on when that is not simply the task's own, and offers the
 * others it has been on. Everything under it, and the changes and the pull request beside it,
 * are of the branch it is on.
 */
function Branches({ notice, state, task, busy, onSwitch }: BranchesProps) {
    const words = useWords();
    const { branch, worktree } = words.terms;
    if (notice === "rebasing") {
        return (
            <div className="publish-branches" role="status">
                <p>
                    A rebase is under way in this {worktree}. Finish it or abort it, in the terminal
                    or through the {words.terms.agent}, before anything is {words.terms.pushed} or
                    the {branch} is changed.
                </p>
            </div>
        );
    }
    return (
        <div className="publish-branches" role="status">
            <p>{branchesSaid(state, task.branch, words)}</p>
            <label>
                {capitalized(branch)}
                <select
                    className="picker"
                    value={state.branch ?? ""}
                    disabled={busy}
                    title={`Runs git switch. Changes that are not ${words.terms.committed} come along unless they conflict.`}
                    onChange={(event) => onSwitch(event.target.value)}
                >
                    {state.branch === null && <option value="">none</option>}
                    {state.branches.map((name) => (
                        <option key={name} value={name}>
                            {name === task.branch
                                ? `${name} (this ${words.terms.task}'s own)`
                                : name}
                        </option>
                    ))}
                </select>
            </label>
        </div>
    );
}

interface CommitFormProps {
    /** The task whose message it holds: each task's stays its own. */
    taskId: number;
    busy: boolean;
    /** Has a message written for what changed. */
    write(): Promise<string>;
    /** Commits under the message in the box, which empties once that is done (`publish`). */
    onCommit(): void;
}

/** How many lines the commit box shows: as many as the message has, within reason. */
function messageRows(message: string): number {
    return Math.min(8, Math.max(1, message.split("\n").length));
}

function CommitForm({ taskId, busy, write, onCommit }: CommitFormProps) {
    const report = useStore((state) => state.report);
    const words = useWords();
    const message = useStore((state) => state.commitDrafts[taskId] ?? "");
    const editCommitDraft = useStore((state) => state.editCommitDraft);
    // A message written while another task is open still lands in this task's box.
    const setMessage = (text: string) => editCommitDraft(taskId, text);
    const { writing, setWriting } = useWriting(taskId);
    const commit = () => {
        if (busy || message.trim() === "") {
            return;
        }
        onCommit();
    };
    const generate = () => {
        setWriting(true);
        write()
            .then(setMessage, report)
            .finally(() => setWriting(false));
    };
    return (
        <form
            className="publish-form publish-commit"
            onSubmit={(event) => {
                event.preventDefault();
                commit();
            }}
        >
            <div className="publish-message">
                <textarea
                    className="publish-input publish-message-input"
                    aria-label={`${capitalized(words.terms.commit)} message`}
                    placeholder={
                        writing
                            ? words.readingChanges
                            : `${capitalized(words.terms.commit)} message`
                    }
                    rows={messageRows(message)}
                    disabled={writing}
                    value={message}
                    onChange={(event) => setMessage(event.target.value)}
                    onKeyDown={(event) => {
                        // Enter commits, as it did in a one-line box; Shift Enter is a new line.
                        if (event.key === "Enter" && !event.shiftKey) {
                            event.preventDefault();
                            commit();
                        }
                    }}
                />
                <WriteButton
                    label={words.writeMessage}
                    writing={writing}
                    disabled={busy}
                    onClick={generate}
                />
            </div>
            <button type="submit" className="button" disabled={busy || message.trim() === ""}>
                {busy
                    ? `${capitalized(words.terms.committing)}…`
                    : `${capitalized(words.terms.commit)} all`}
            </button>
        </form>
    );
}

interface WriteButtonProps {
    /** What it has written, for its tooltip. */
    label: string;
    writing: boolean;
    disabled: boolean;
    onClick(): void;
}

/** The small button inside a text box that has its text written from the task's work. */
function WriteButton({ label, writing, disabled, onClick }: WriteButtonProps) {
    return (
        <button
            type="button"
            className="publish-write"
            aria-label={label}
            title={label}
            aria-busy={writing}
            disabled={writing || disabled}
            onClick={onClick}
        >
            <svg
                className="publish-write-mark"
                viewBox="0 0 16 16"
                aria-hidden="true"
                data-writing={writing}
            >
                <path d="M7 1.5 8.4 5.6 12.5 7 8.4 8.4 7 12.5 5.6 8.4 1.5 7 5.6 5.6Z" />
                <path d="M12.5 10.5l.6 1.4 1.4.6-1.4.6-.6 1.4-.6-1.4-1.4-.6 1.4-.6Z" />
            </svg>
        </button>
    );
}

interface PullFormProps extends Props {
    busy: boolean;
    /** Has a title and a description written for the branch. */
    write(): Promise<PullDraft>;
    /** Opens it, and with `link`, links it from its siblings' open pull requests too. */
    onOpen(draft: PullDraft, asDraft: boolean, link: boolean): void;
}

/**
 * The pull request's title and description, started from the task's commits, to edit first. A
 * member task's, while its siblings have pull requests open, has a box, ticked to begin with,
 * that links the new one from each of theirs once it is open.
 */
function PullForm({ project, task, busy, write, onOpen }: PullFormProps) {
    const report = useStore((state) => state.report);
    const words = useWords();
    const projects = useStore((state) => state.projects);
    const pulls = useStore((state) => state.pulls);
    const siblings = openSiblingPulls(projects, pulls, task);
    const [draft, setDraft] = useState<PullDraft | null>(null);
    const [asDraft, setAsDraft] = useState(false);
    const [link, setLink] = useState(true);
    const { writing, setWriting } = useWriting(task.id);
    const generate = () => {
        setWriting(true);
        write()
            .then(setDraft, report)
            .finally(() => setWriting(false));
    };
    if (draft === null) {
        return (
            <button
                type="button"
                className="button"
                onClick={() => api.taskPullDraft(project, task.name).then(setDraft, report)}
            >
                Open {withArticle(words.terms.pullRequest)}…
            </button>
        );
    }
    return (
        <form
            className="publish-form publish-pull"
            onSubmit={(event) => {
                event.preventDefault();
                onOpen(draft, asDraft, link && siblings.length > 0);
            }}
        >
            <div className="publish-message">
                <input
                    className="publish-input publish-title-input"
                    aria-label={`${capitalized(words.terms.pullRequest)} title`}
                    placeholder={writing ? `Reading the ${words.terms.branch}…` : "Title"}
                    disabled={writing}
                    value={draft.title}
                    onChange={(event) => setDraft({ ...draft, title: event.target.value })}
                />
                {/* One press writes both the title and the description under it. */}
                <WriteButton
                    label={words.writePull}
                    writing={writing}
                    disabled={busy}
                    onClick={generate}
                />
            </div>
            <textarea
                className="publish-input"
                aria-label={`${capitalized(words.terms.pullRequest)} description`}
                placeholder={writing ? `Reading the ${words.terms.branch}…` : "Description"}
                rows={6}
                disabled={writing}
                value={draft.body}
                onChange={(event) => setDraft({ ...draft, body: event.target.value })}
            />
            <label className="publish-draft">
                <input
                    type="checkbox"
                    checked={asDraft}
                    onChange={(event) => setAsDraft(event.target.checked)}
                />
                Open as a draft
            </label>
            {siblings.length > 0 && (
                <label
                    className="publish-draft"
                    title={`Adds a link to the new ${words.terms.pullRequest} at the end of each one's description`}
                >
                    <input
                        type="checkbox"
                        checked={link}
                        onChange={(event) => setLink(event.target.checked)}
                    />
                    {linkSiblingsSaid(siblings)}
                </label>
            )}
            <div className="publish-actions">
                <button type="button" className="button" onClick={() => setDraft(null)}>
                    Cancel
                </button>
                <button
                    type="submit"
                    className="button button-primary"
                    disabled={busy || writing || draft.title.trim() === ""}
                >
                    {busy ? "Opening…" : `Open into ${task.base_ref.replace(/^origin\//, "")}`}
                </button>
            </div>
        </form>
    );
}
