import { useEffect, useMemo, useRef, useState } from "react";
import { draftIntoTask } from "../actions";
import { api } from "../api";
import type { Guide, GuideStop, ModelList, PullUnderReview } from "../api/types";
import { type FileInDiff, splitPath } from "../diff";
import {
    cutDiff,
    type GuideHeld,
    type GuideStep,
    guideOutOfDate,
    guideSteps,
    kindSaid,
    rangeSaid,
    readAgainFor,
    type StopFile,
    shortOid,
    stepTitle,
    stepWithin,
    stopFiles,
    stopMessage,
    type UncoveredFile,
    writerSaid,
    writtenSaid,
} from "../guide";
import { writtenHotkey } from "../hotkeys";
import { everyModelOf } from "../models";
import { draftKey } from "../reviewing";
import { useStore } from "../store";
import { UntrustedMarkdown } from "./Markdown";
import { useAgents } from "./options";
import { ProgressBar } from "./ProgressBar";
import { FileDiff, type ThreadPlace } from "./PullFiles";

interface Props {
    project: string;
    pull: PullUnderReview;
    /** Its diff, file by file. */
    diffs: FileInDiff[];
    /** Reads the pull request again, once a reply went. */
    onChanged(): void;
}

/**
 * A pull request's guide, the tab beside its files: an agent's reading of it in order, one step
 * at a time, each stop's lines drawn from the diff, to comment on into the same review draft as
 * the files, and a way to ask about a stop. The guide kept is read when the tab is first shown;
 * one is written only when asked, and one written before stays shown, in full, meanwhile. What
 * the writer wrote is drawn as plain text and `UntrustedMarkdown`, never as HTML of its own.
 */
export function PullGuide({ project, pull, diffs, onChanged }: Props) {
    const key = draftKey(project, pull.number);
    const held = useStore((state) => state.guides[key]);
    const readGuide = useStore((state) => state.readGuide);
    useEffect(() => {
        void readGuide(api, project, pull.number);
    }, [readGuide, project, pull.number]);
    useReadForGuide(held?.guide ?? null, pull.head_oid, onChanged);
    if (held === undefined) {
        return <p className="reviews-note">Reading the guide…</p>;
    }
    return (
        <div className="review-guide">
            <GuideHead project={project} pull={pull} held={held} />
            {held.guide !== null && (
                <GuideShown
                    project={project}
                    pull={pull}
                    diffs={diffs}
                    guide={held.guide}
                    onChanged={onChanged}
                />
            )}
        </div>
    );
}

/**
 * Reads the pull request again when a guide comes, written or read, on another head than the
 * one shown, which may be newer: so its lines are cut from the diff it was written on, and
 * comments start on that head. Once per guide head, so it cannot go round (`readAgainFor`).
 */
function useReadForGuide(guide: Guide | null, head: string, readAgain: () => void) {
    const readFor = useRef(new Set<string>());
    useEffect(() => {
        if (guide !== null && readAgainFor(guide, head, readFor.current)) {
            readFor.current.add(guide.head);
            readAgain();
        }
    }, [guide, head, readAgain]);
}

/**
 * The agent's name, as the agents menu names it, or its id until the agents are read; and the
 * models it offers on any account, to name the writer's model by.
 */
function useWriter(id: string): { name: string; models: ModelList } {
    const agent = useAgents().find((one) => one.id === id);
    return { name: agent?.name ?? id, models: everyModelOf(agent) };
}

interface HeadProps {
    project: string;
    pull: PullUnderReview;
    held: GuideHeld;
}

/**
 * Who wrote the guide, on which head and when, and a way to write it again; or, with none
 * kept, who would write one and a way to ask for it. Whether it is out of date, what was cut,
 * and why the last try failed.
 */
function GuideHead({ project, pull, held }: HeadProps) {
    const writeGuide = useStore((state) => state.writeGuide);
    const write = () => void writeGuide(api, project, pull.number);
    const { guide, writing, problem } = held;
    return (
        <div className="guide-head">
            <div className="guide-head-line">
                {guide === null ? <NoGuide /> : <WrittenBy guide={guide} />}
                <button
                    type="button"
                    className={guide === null ? "button button-primary" : "button"}
                    disabled={writing}
                    title="An agent reads the pull request's diff and its own text, with no tools and nothing checked out, and writes the guide in their place"
                    onClick={write}
                >
                    {guide === null ? "Write a guide" : "Write again"}
                </button>
            </div>
            {writing && (
                <p className="guide-writing">
                    Writing the guide{guide === null ? "" : " again"}: it takes a minute or so.
                </p>
            )}
            {guide !== null && guideOutOfDate(guide, pull.head_oid) && (
                <p className="review-cut">
                    Written on <code className="guide-oid">{shortOid(guide.head)}</code>; the pull
                    request has moved on to{" "}
                    <code className="guide-oid">{shortOid(pull.head_oid)}</code>. Write again reads
                    it as it is now.
                </p>
            )}
            {problem !== null && (
                <p className="review-cut">
                    {problem.reading
                        ? "The guide kept could not be read: "
                        : "No guide was written: "}
                    {problem.said}
                </p>
            )}
            {guide?.cut && <p className="review-cut">{guide.cut}</p>}
            {/* Laid over the head's lower edge, so that nothing moves when it comes and goes. */}
            {writing && <ProgressBar label="Writing the guide" share={null} />}
        </div>
    );
}

/** Who writes a guide, as the settings choose: said before there is one. */
function NoGuide() {
    const agent = useStore((state) => state.settings?.guide_agent ?? "");
    const model = useStore((state) => state.settings?.guide_model ?? "");
    const { name, models } = useWriter(agent);
    return (
        <p className="guide-written">
            No guide yet. {writerSaid({ agent, model: model || null }, name, models)} writes one
            from the pull request's diff and its own text, with no tools and nothing checked out.
            Settings › Agents chooses who writes it.
        </p>
    );
}

function WrittenBy({ guide }: { guide: Guide }) {
    const { name, models } = useWriter(guide.writer.agent);
    const now = Date.now() / 1000;
    return (
        <p className="guide-written">
            Written by {writerSaid(guide.writer, name, models)} on{" "}
            <code className="guide-oid">{shortOid(guide.head)}</code>,{" "}
            {writtenSaid(guide.written_at, now)}. An agent wrote it from the diff: read it as a way
            in, not a verdict.
        </p>
    );
}

interface ShownProps {
    project: string;
    pull: PullUnderReview;
    diffs: FileInDiff[];
    guide: Guide;
    onChanged(): void;
}

/** The guide's step the pull request is at, and the way to the others. */
function GuideShown({ project, pull, diffs, guide, onChanged }: ShownProps) {
    const key = draftKey(project, pull.number);
    const steps = useMemo(() => guideSteps(guide), [guide]);
    const stepGuide = useStore((state) => state.stepGuide);
    const at = stepWithin(
        useStore((state) => state.guideAt[key] ?? 0),
        steps.length,
    );
    const step = steps[at];
    const top = useRef<HTMLDivElement>(null);
    // Each step is read from its start.
    // biome-ignore lint/correctness/useExhaustiveDependencies: at exists to trigger the scroll
    useEffect(() => {
        top.current?.closest(".review-scroll")?.scrollTo({ top: 0 });
    }, [at]);
    if (step === undefined) {
        return null;
    }
    const by = (change: number) => stepGuide(key, change, steps.length);
    return (
        <>
            <div className="guide-nav" ref={top}>
                <button
                    type="button"
                    className="button"
                    disabled={at === 0}
                    title={`The step before (${writtenHotkey("guide-back")})`}
                    onClick={() => by(-1)}
                >
                    Back
                </button>
                <button
                    type="button"
                    className="button"
                    disabled={at === steps.length - 1}
                    title={`The next step (${writtenHotkey("guide-next")})`}
                    onClick={() => by(1)}
                >
                    Next
                </button>
                <span className="guide-where">
                    {stepTitle(step, guide.stops.length)} · step {at + 1} of {steps.length}
                </span>
                {step.kind === "stop" && (
                    <AskAboutStop
                        project={project}
                        pull={pull}
                        number={step.number}
                        stop={step.stop}
                        diffs={diffs}
                    />
                )}
            </div>
            <StepShown
                pull={pull}
                diffs={diffs}
                step={step}
                onChanged={onChanged}
                project={project}
            />
        </>
    );
}

interface StepProps {
    project: string;
    pull: PullUnderReview;
    diffs: FileInDiff[];
    step: GuideStep;
    onChanged(): void;
}

function StepShown({ project, pull, diffs, step, onChanged }: StepProps) {
    switch (step.kind) {
        case "stop":
            return (
                <StopShown
                    project={project}
                    pull={pull}
                    diffs={diffs}
                    stop={step.stop}
                    onChanged={onChanged}
                />
            );
        case "mechanical":
            return (
                <section className="guide-step" aria-label="Mechanical changes">
                    <h3 className="guide-title">Mechanical changes</h3>
                    <p className="guide-hint">
                        What needs no decision, as the guide groups it: worth a glance under Files.
                    </p>
                    {step.groups.map((group) => (
                        <section key={group.kind} className="guide-group">
                            <h4>{kindSaid(group.kind)}</h4>
                            <FileList
                                pull={pull}
                                files={group.files.map((path) => ({ path, unread: false }))}
                            />
                        </section>
                    ))}
                </section>
            );
        case "not_covered":
            return (
                <section className="guide-step" aria-label="Not covered">
                    <h3 className="guide-title">Not covered</h3>
                    {step.cut && <p className="review-cut">{step.cut}</p>}
                    <p className="guide-hint">
                        Files no stop or group of the guide names: read them under Files.
                    </p>
                    <FileList pull={pull} files={step.files} />
                </section>
            );
    }
}

/** Files of the pull request, each with its counts, and those the writer never read marked. */
function FileList({ pull, files }: { pull: PullUnderReview; files: UncoveredFile[] }) {
    return (
        <ul className="guide-files">
            {files.map((file) => {
                const counted = pull.files.find((one) => one.path === file.path);
                return (
                    <li key={file.path} className="guide-file">
                        <code className="guide-file-path">{file.path}</code>
                        {counted && (
                            <span className="counts">
                                <span className="count-added">+{counted.additions}</span>
                                <span className="count-removed">−{counted.deletions}</span>
                            </span>
                        )}
                        {file.unread && (
                            <span
                                className="guide-unread"
                                title="It did not fit under the limit: the writer saw only its name"
                            >
                                not read
                            </span>
                        )}
                    </li>
                );
            })}
        </ul>
    );
}

interface StopProps {
    project: string;
    pull: PullUnderReview;
    diffs: FileInDiff[];
    stop: GuideStop;
    onChanged(): void;
}

/** A stop: its title as plain text, why as untrusted Markdown, then each file's lines. */
function StopShown({ project, pull, diffs, stop, onChanged }: StopProps) {
    const files = useMemo(() => stopFiles(stop), [stop]);
    const byPath = useMemo(() => new Map(diffs.map((diff) => [diff.path, diff])), [diffs]);
    const place = useMemo<ThreadPlace>(
        () => ({ project, number: pull.number, head: pull.head_oid, onChanged }),
        [project, pull.number, pull.head_oid, onChanged],
    );
    return (
        <section className="guide-step" aria-label={stop.title}>
            <h3 className="guide-title">
                {stop.title}
                {stop.look_closely && (
                    <span
                        className="guide-closely"
                        title="The guide says this needs a decision only a maintainer can make"
                    >
                        Look closely
                    </span>
                )}
            </h3>
            <div className="guide-why">
                <UntrustedMarkdown text={stop.why} />
            </div>
            {files.map((file) => (
                <PlaceShown
                    key={file.path}
                    file={file}
                    diff={byPath.get(file.path)}
                    threads={pull.threads}
                    place={place}
                />
            ))}
        </section>
    );
}

interface PlaceProps {
    file: StopFile;
    diff: FileInDiff | undefined;
    threads: PullUnderReview["threads"];
    place: ThreadPlace;
}

/** A file a stop points at: its path and lines, and its diff cut to them, with their threads. */
function PlaceShown({ file, diff, threads, place }: PlaceProps) {
    const { folder, name } = splitPath(file.path);
    const cut = useMemo(
        () => (diff === undefined ? undefined : cutDiff(diff.text, file.ranges)),
        [diff, file.ranges],
    );
    return (
        <div className="change review-file guide-place">
            <div className="change-line" data-open="true">
                <span className="change-row">
                    <span className="change-path" title={file.path}>
                        <bdi>
                            <span className="change-folder">{folder}</span>
                            {name}
                        </bdi>
                    </span>
                    <span className="guide-lines">
                        {file.ranges === null
                            ? "the whole file"
                            : `lines ${file.ranges.map(rangeSaid).join(", ")}`}
                    </span>
                </span>
            </div>
            <FileDiff
                path={file.path}
                diff={diff}
                threads={threads}
                place={place}
                cut={cut}
                above={false}
            />
        </div>
    );
}

interface AskProps {
    project: string;
    pull: PullUnderReview;
    /** The stop's number, counted from 1. */
    number: number;
    stop: GuideStop;
    diffs: FileInDiff[];
}

/** Puts the stop and its lines into a new message, for the user to add the question and send. */
function AskAboutStop({ project, pull, number, stop, diffs }: AskProps) {
    const report = useStore((state) => state.report);
    const [asking, setAsking] = useState(false);
    const ask = () => {
        setAsking(true);
        askAbout(project, pull, stopMessage(pull, number - 1, stop, diffs))
            .catch(report)
            .finally(() => setAsking(false));
    };
    return (
        <button
            type="button"
            className="button guide-ask"
            disabled={asking}
            title="Puts this stop and its lines into a message for you to finish and send: to the task on the pull request's branch if there is one, else to a new chat"
            onClick={ask}
        >
            Ask about this stop
        </button>
    );
}

/**
 * Puts a message about a pull request into the box of the latest session of the task on its
 * branch, as Work on this pull request does, or else of a new chat. Never sent: the user reads
 * it, and writes the question, first.
 */
async function askAbout(project: string, pull: PullUnderReview, message: string) {
    const work = await api.projectReviewWork(project, pull.number);
    if (work.task === null) {
        useStore.getState().startChatWith(message);
        return;
    }
    await draftIntoTask(project, work.task, message);
}
