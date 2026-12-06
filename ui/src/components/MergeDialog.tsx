import { type ReactNode, useEffect, useRef, useState } from "react";
import { api } from "../api";
import type {
    MergeMethod,
    MergeOutcome,
    MergeRules,
    MergeWhen,
    Pull,
    ReviewerList,
    Task,
} from "../api/types";
import { askedSaid, ON_GITHUB, reviewerChoices, reviewersNote } from "../askReview";
import {
    asksForReview,
    choiceGone,
    type FactTone,
    githubRefusal,
    heldBack,
    METHOD_NAMES,
    type MergeFact,
    mergeButton,
    mergeFacts,
    mergeProblem,
    mergeSaid,
    methodSaid,
    outcomeSaid,
    shortHead,
    type WhenChoice,
    whenChoices,
} from "../merging";
import { checksBar } from "../pulls";
import { putAwayDoes } from "../putAway";
import { useStore } from "../store";
import { usePull } from "../usePull";
import { useWords } from "../useWords";
import { Autocomplete } from "./Autocomplete";
import { Dialog } from "./Dialog";
import { PutAwayButton } from "./PutAway";
import { Segmented } from "./Segmented";

interface Props {
    project: string;
    task: Task;
    /** The pull request as it was when the dialog was asked for. */
    opened: Pull;
    onClose(): void;
}

/** What came of the merge the dialog made, with the pull request it was of. */
interface Done {
    outcome: MergeOutcome;
    pull: Pull;
    method: MergeMethod;
}

/** What went wrong, as a dialog says it. */
function said(error: unknown): string {
    return mergeProblem(String(error).replace(/^Error: /, ""));
}

/**
 * The rules of the repository, asked for when the dialog opens, and the method chosen from
 * them. The pull request is read once more too: it is merged at the head the user sees.
 */
function useMergeRules(project: string, task: Task, onProblem: (problem: string) => void) {
    const loadPull = useStore((state) => state.loadPull);
    const [rules, setRules] = useState<MergeRules | null>(null);
    const [method, setMethod] = useState<MergeMethod | null>(null);
    useEffect(() => {
        let current = true;
        void loadPull(api, project, task.name, task.id);
        api.projectMergeRules(project)
            .then((found) => {
                if (current) {
                    setRules(found);
                    setMethod((chosen) => chosen ?? found.method);
                }
            })
            .catch((error: unknown) => current && onProblem(said(error)));
        return () => {
            current = false;
        };
    }, [project, task.name, task.id, loadPull, onProblem]);
    return { rules, method, setMethod };
}

/**
 * The branch the worktree is on, which the pull request goes from: never `task.branch`, which
 * something may have switched away from. Nothing while it is read, or if it cannot be.
 */
function useHeadBranch(project: string, name: string): string | null {
    const [branch, setBranch] = useState<string | null>(null);
    useEffect(() => {
        let current = true;
        api.taskUnpublished(project, name)
            .then((read) => current && setBranch(read.branch))
            // Only its chip is left out: where the pull request goes is said all the same.
            .catch(() => undefined);
        return () => {
            current = false;
        };
    }, [project, name]);
    return branch;
}

/**
 * Asks one thing at a time: busy meanwhile, saying what it does, and what went wrong kept to be
 * said.
 */
function useAsking() {
    const [doing, setDoing] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const run = async (saying: string, asked: () => Promise<void>) => {
        setDoing(saying);
        setProblem(null);
        try {
            await asked();
        } catch (error) {
            setProblem(said(error));
        } finally {
            setDoing(null);
        }
    };
    return { busy: doing !== null, doing, problem, setProblem, run };
}

/**
 * Who can be asked to review the pull request, read each time the list of them opens, never
 * before: the latest answer is kept, and why it could not be read, if it could not.
 */
function useReviewers(project: string, name: string) {
    const [list, setList] = useState<ReviewerList | null>(null);
    const [reading, setReading] = useState(false);
    const [unread, setUnread] = useState<string | null>(null);
    // Only the answer to the latest reading is taken, and none once the dialog is gone.
    const latest = useRef(0);
    useEffect(() => {
        const asked = latest;
        return () => {
            asked.current += 1;
        };
    }, []);
    const read = () => {
        latest.current += 1;
        const mine = latest.current;
        const current = () => latest.current === mine;
        setReading(true);
        setUnread(null);
        api.taskPullReviewers(project, name)
            .then((found) => current() && setList(found))
            .catch((error: unknown) => current() && setUnread(said(error)))
            .finally(() => current() && setReading(false));
    };
    return { list, reading, unread, read };
}

/**
 * Asks someone to review the pull request, as the dialog's other questions are asked, one at a
 * time; or opens it on GitHub, to ask there. Gives whom the user asked from here, in order.
 */
function useAskForReview(
    project: string,
    task: Task,
    asking: Pick<ReturnType<typeof useAsking>, "busy" | "run">,
) {
    const report = useStore((state) => state.report);
    const [asked, setAsked] = useState<string[]>([]);
    const askForReview = (login: string) => {
        if (login === ON_GITHUB) {
            void api.taskPullOpen(project, task.name, null).catch(report);
            return;
        }
        if (asking.busy) {
            return;
        }
        void asking.run(`Asking ${login} to review…`, async () => {
            await api.taskPullAskReview(project, task.name, login);
            setAsked((before) => (before.includes(login) ? before : [...before, login]));
        });
    };
    return { asked, askForReview };
}

/** A merge, drawn as its branches: one leaving the line and coming back into it. */
const MERGE_ICON = (
    <>
        <circle cx="4.5" cy="3.5" r="1.5" />
        <circle cx="4.5" cy="12.5" r="1.5" />
        <circle cx="11.5" cy="8" r="1.5" />
        <path d="M4.5 5v6M4.5 5c0 2 2 3 5.5 3" />
    </>
);

/**
 * Merges a task's pull request: where it goes from and to and at which commit, a row each for
 * its checks, review and conflicts, then when to merge (once ready by GitHub's auto-merge, now,
 * now although checks failed, or past the rules as admin) and how. Auto-merge that is on is
 * said on a card of its own, from which it is turned off at once. A merge cannot be taken back, so a click beside the dialog
 * never closes it, and the main button says what it does.
 */
export function MergeDialog({ project, task, opened, onClose }: Props) {
    const words = useWords();
    const pull = usePull(task) ?? opened;
    const { busy, doing, problem, setProblem, run } = useAsking();
    const { rules, method, setMethod } = useMergeRules(project, task, setProblem);
    const branch = useHeadBranch(project, task.name);
    const [when, setWhen] = useState<MergeWhen>("now");
    const [done, setDone] = useState<Done | null>(null);
    const { asked, askForReview } = useAskForReview(project, task, { busy, run });

    const merge = (chosen: MergeMethod) =>
        run("Merging…", async () => {
            const read = await api.taskPullMerge(project, task.name, chosen, when, pull.head);
            setDone({ outcome: read.outcome, pull: read.pull ?? pull, method: chosen });
        });
    const autoOff = () =>
        run("Turning off auto-merge…", async () => {
            await api.taskPullAutoMergeOff(project, task.name);
        });

    const title = `Merge ${words.terms.pullRequest} #${pull.number}`;
    if (done) {
        return (
            <MergeDone project={project} task={task} done={done} title={title} onClose={onClose} />
        );
    }
    const repository = words.terms.repository;
    const choices = rules ? whenChoices(pull, rules, repository) : [];
    const chosen = choices.find((choice) => choice.when === when);
    const held = heldBack(pull, when, repository) ?? choiceGone(chosen);
    const refusedBy = problem === null ? null : githubRefusal(problem, pull.number);
    return (
        <Dialog
            title={title}
            icon={MERGE_ICON}
            iconTone="moss"
            size="medium"
            onClose={onClose}
            dismiss="Cancel"
            busy={busy}
            problem={refusedBy === null ? problem : null}
            // What the main button does, or why it is held back, where scrolling cannot hide it.
            aside={
                method && (
                    <p className="merge-said">{held ?? doing ?? mergeSaid(pull, when, method)}</p>
                )
            }
            actions={
                <button
                    type="button"
                    className="button button-primary"
                    disabled={method === null || held !== null}
                    onClick={() => method && void merge(method)}
                >
                    {mergeButton(when)}
                </button>
            }
        >
            <Branches pull={pull} branch={branch} />
            <Facts
                pull={pull}
                asked={asked}
                ask={<ReviewerPicker project={project} task={task} onAsk={askForReview} />}
            />
            {rules !== null && (
                <MergeChoices
                    rules={rules}
                    choices={choices}
                    when={when}
                    method={method}
                    busy={busy}
                    onWhen={setWhen}
                    onMethod={setMethod}
                    onAutoOff={() => void autoOff()}
                />
            )}
            {rules === null && problem === null && (
                <p className="merge-note">Reading what the {repository} allows…</p>
            )}
            {refusedBy !== null && <GitHubRefused {...refusedBy} />}
        </Dialog>
    );
}

/**
 * GitHub's refusal, to merge or to ask for a review, in its own words, on a card of its own:
 * brought into view as it comes, at the end of the choices it answers.
 */
function GitHubRefused({ title, said }: { title: string; said: string }) {
    const card = useRef<HTMLDivElement>(null);
    useEffect(() => {
        card.current?.scrollIntoView({ block: "nearest" });
    }, []);
    return (
        <div ref={card} className="merge-refused" role="alert">
            <svg className="merge-refused-icon" viewBox="0 0 16 16" aria-hidden="true">
                <circle cx="8" cy="8" r="6.5" />
                <path d="M6 6l4 4M10 6l-4 4" />
            </svg>
            <span className="merge-refused-text">
                <span className="merge-refused-title">{title}</span>
                <span className="merge-refused-said">In its words: “{said}”</span>
            </span>
        </div>
    );
}

/**
 * What came of the merge. Once it merged, the task is finished: putting it away is offered,
 * and only done when the user says so.
 */
function MergeDone(props: {
    project: string;
    task: Task;
    done: Done;
    title: string;
    onClose(): void;
}) {
    const { project, task, done, title, onClose } = props;
    const words = useWords();
    const settings = useStore((state) => state.settings);
    const offered = done.outcome === "merged" && task.done_at === null;
    return (
        <Dialog
            title={title}
            icon={MERGE_ICON}
            iconTone={done.outcome === "merged" ? "lilac" : "moss"}
            size="medium"
            onClose={onClose}
            dismiss={offered ? "Keep it" : "Close"}
            actions={
                offered && (
                    <PutAwayButton
                        project={project}
                        task={task}
                        primary={true}
                        label="Put away"
                        onDone={onClose}
                    />
                )
            }
        >
            {done.outcome === "merged" ? (
                <div className="merge-merged">
                    <span className="merge-merged-head">
                        Merged <span className="mono">#{done.pull.number}</span> into{" "}
                        <span className="mono">{done.pull.base || "its base"}</span>
                    </span>
                    <p className="merge-merged-said">
                        {methodSaid(done.method)}
                        {offered && ` Put the ${words.terms.task} away? ${putAwayDoes(settings)}`}
                    </p>
                </div>
            ) : (
                <p className="merge-done" data-outcome={done.outcome}>
                    {outcomeSaid(done.outcome, done.pull, done.method)}
                </p>
            )}
        </Dialog>
    );
}

/**
 * The title, and where the pull request goes: from the branch the worktree is on into its base,
 * at the commit that is merged, named in full when pointed at.
 */
function Branches({ pull, branch }: { pull: Pull; branch: string | null }) {
    return (
        <div className="merge-head">
            <p className="merge-title">{pull.title}</p>
            <div className="merge-branches">
                {branch ? (
                    <>
                        <span className="merge-branch">
                            <svg
                                className="merge-branch-icon"
                                viewBox="0 0 16 16"
                                aria-hidden="true"
                            >
                                <circle cx="5" cy="3.5" r="1.5" />
                                <circle cx="5" cy="12.5" r="1.5" />
                                <circle cx="11" cy="5.5" r="1.5" />
                                <path d="M5 5v6M11 7c0 2.5-2 3-6 4" />
                            </svg>
                            {branch}
                        </span>
                        <svg
                            className="merge-into"
                            viewBox="0 0 16 16"
                            role="img"
                            aria-label="into"
                        >
                            <path d="M3 8h10M9.5 4.5L13 8l-3.5 3.5" />
                        </svg>
                    </>
                ) : (
                    <span className="merge-at">into</span>
                )}
                <span className="merge-branch">{pull.base || "its base"}</span>
                <span className="merge-at" title={pull.head}>
                    at {shortHead(pull.head)}
                </span>
            </div>
        </div>
    );
}

/** The mark of a fact's row, its shape as well as its colour saying how it stands. */
function FactMark({ fact }: { fact: MergeFact }) {
    return (
        <svg
            className="merge-fact-mark"
            data-tone={fact.tone}
            viewBox="0 0 16 16"
            aria-hidden="true"
        >
            <FactShape fact={fact} />
        </svg>
    );
}

/** A row's shape: a reviewer, a base that moved on, a warning, or how the row stands. */
function FactShape({ fact }: { fact: MergeFact }) {
    switch (fact.key) {
        case "review":
            return <ReviewShape tone={fact.tone} />;
        case "behind":
            return <path d="M8 13V3M4 7l4-4 4 4" />;
        case "unstable":
            return (
                <>
                    <path d="M8 2l6.5 11.5h-13z" />
                    <path d="M8 6.5v3M8 11.5v.01" />
                </>
            );
        default:
            return <ToneShape tone={fact.tone} />;
    }
}

/** A reviewer, ticked once they approved. */
function ReviewShape({ tone }: { tone: FactTone }) {
    return tone === "passed" ? (
        <ToneShape tone={tone} />
    ) : (
        <>
            <circle cx="8" cy="5.5" r="2.5" />
            <path d="M3 14c.5-3 2.5-4.5 5-4.5s4.5 1.5 5 4.5" />
        </>
    );
}

/** A tick, a cross, an arc that turns, a bang, or an empty ring. */
function ToneShape({ tone }: { tone: FactTone }) {
    switch (tone) {
        case "passed":
            return (
                <>
                    <circle cx="8" cy="8" r="6.5" />
                    <path d="M5.3 8.2l1.8 1.8 3.6-3.8" />
                </>
            );
        case "failed":
            return (
                <>
                    <circle cx="8" cy="8" r="6.5" />
                    <path d="M5.7 5.7l4.6 4.6M10.3 5.7l-4.6 4.6" />
                </>
            );
        case "running":
            return <path className="merge-fact-turning" d="M8 1.5a6.5 6.5 0 1 1-6.5 6.5" />;
        case "waiting":
            return (
                <>
                    <circle cx="8" cy="8" r="6.5" />
                    <path d="M8 4.5v4M8 11v.01" />
                </>
            );
        case "none":
            return <circle cx="8" cy="8" r="6.5" />;
    }
}

interface FactsProps {
    pull: Pull;
    /** Whom the user asked to review from the dialog, which the review's row says. */
    asked: string[];
    /** What asks for a review, in the review's row while one is wanted. */
    ask: ReactNode;
}

/**
 * What stands between the pull request and a merge, a row each: checks with their bar, the
 * review with a way to ask for one, conflicts, and GitHub's requirements where it said.
 */
function Facts({ pull, asked, ask }: FactsProps) {
    const words = useWords();
    const wanted = asksForReview(pull.review);
    return (
        <ul className="merge-facts">
            {mergeFacts(pull, words.terms.repository).map((fact) => (
                <li key={fact.key} className="merge-fact">
                    <FactMark fact={fact} />
                    <span className="merge-fact-text">
                        <span className="merge-fact-title">{fact.title}</span>
                        <span className="merge-fact-said">
                            {fact.key === "review" && wanted && asked.length > 0
                                ? askedSaid(asked)
                                : fact.said}
                        </span>
                    </span>
                    {fact.key === "checks" && (
                        <span className="merge-bar" aria-hidden="true">
                            {checksBar(pull.checks).map(([outcome, count]) => (
                                <span
                                    key={outcome}
                                    data-outcome={outcome}
                                    style={{ flexGrow: count }}
                                />
                            ))}
                        </span>
                    )}
                    {fact.key === "review" && wanted && <span className="merge-ask">{ask}</span>}
                </li>
            ))}
        </ul>
    );
}

/**
 * Whom to ask for a review: the people GitHub names, read as the list opens and found by login
 * or name, and the pull request on GitHub, to ask there, whatever is typed. It only adds: the
 * chip stays as it is, and the review's row says who was asked.
 */
function ReviewerPicker(props: { project: string; task: Task; onAsk(login: string): void }) {
    const words = useWords();
    const { list, reading, unread, read } = useReviewers(props.project, props.task.name);
    return (
        <Autocomplete
            label="Ask for a review"
            value=""
            onChange={props.onAsk}
            choices={reviewerChoices(list, words.terms.pullRequest)}
            loading={reading}
            onOpen={read}
            note={reviewersNote(list, unread)}
            placeholder="Find by login or name"
            says={{ loading: "Reading who can be asked…", none: "Nobody matches" }}
            face="Ask for a review…"
            unset={true}
        />
    );
}

interface ChoicesProps {
    rules: MergeRules;
    choices: WhenChoice[];
    when: MergeWhen;
    method: MergeMethod | null;
    busy: boolean;
    onWhen(when: MergeWhen): void;
    onMethod(method: MergeMethod): void;
    onAutoOff(): void;
}

/**
 * GitHub's auto-merge, on: GitHub merges once the requirements are met, which is work under
 * way, so its dot breathes. It is turned off from here, at once.
 */
function AutoMergeOn(props: { said: string; busy: boolean; onAutoOff(): void }) {
    return (
        <div className="merge-auto-on">
            <span className="merge-auto-on-head">
                <span className="merge-auto-on-dot" aria-hidden="true" />
                Auto-merge is on
            </span>
            <span className="merge-auto-on-said">{props.said}</span>
            <button
                type="button"
                className="button"
                disabled={props.busy}
                onClick={props.onAutoOff}
            >
                Turn off auto-merge
            </button>
        </div>
    );
}

/**
 * When to merge, as a group of radio buttons, and how, from the methods the repository allows.
 * Auto-merge that is on stands apart, above them.
 */
function MergeChoices(props: ChoicesProps) {
    const { rules, choices, when, method, busy, onWhen, onMethod, onAutoOff } = props;
    const words = useWords();
    if (method === null) {
        return <p className="merge-note">This {words.terms.repository} allows no way to merge.</p>;
    }
    const on = choices.find((choice) => choice.state === "on");
    return (
        <>
            {on && <AutoMergeOn said={on.said} busy={busy} onAutoOff={onAutoOff} />}
            <fieldset className="merge-when" disabled={busy}>
                <legend className="merge-label">When</legend>
                {choices
                    .filter((choice) => choice !== on)
                    .map((choice) => (
                        <div
                            key={choice.when}
                            className="merge-when-choice"
                            data-when={choice.when}
                            data-state={choice.state}
                        >
                            <label className="merge-when-label">
                                <input
                                    type="radio"
                                    className="merge-when-input"
                                    name="merge-when"
                                    checked={when === choice.when}
                                    disabled={choice.state !== "open"}
                                    onChange={() => onWhen(choice.when)}
                                />
                                <span className="merge-when-text">
                                    <span className="merge-when-name">{choice.name}</span>
                                    <span className="merge-when-said">{choice.said}</span>
                                </span>
                            </label>
                        </div>
                    ))}
            </fieldset>
            <div className="merge-how">
                <span className="merge-label" aria-hidden="true">
                    How
                </span>
                <Segmented
                    label="How the commits go in"
                    value={method}
                    onChange={(chosen) => onMethod(chosen as MergeMethod)}
                    options={rules.methods.map((known) => [known, METHOD_NAMES[known]])}
                    disabled={busy}
                />
            </div>
        </>
    );
}
