import { type MouseEvent, useEffect, useState } from "react";
import { api } from "../api";
import type { Memories, Memory } from "../api/types";
import { problemOf } from "../branchPrefix";
import {
    FOLDER_GUESSED,
    type MemoryLink,
    memoriesReading,
    memoryCount,
    memoryLine,
    memoryLink,
    memoryMissing,
    memoryShown,
    NO_MEMORIES,
    withoutFrontMatter,
} from "../memories";
import { skeletonWidth } from "../skeleton";
import { useStore } from "../store";
import { Dialog } from "./Dialog";
import { IconButton, ReloadIcon } from "./IconButton";
import { Markdown } from "./Markdown";
import { editorName } from "./options";
import { Skeleton } from "./Skeleton";

/** How many skeleton rows hold the list's room while the folder is read: more than fit, cut off. */
const SKELETON_ROWS = 8;

/** How many lines each paragraph of a memory's skeleton has, while its text is read. */
const SKELETON_PARAGRAPHS = [3, 2, 4];

/**
 * What Claude Code keeps in its auto-memory for a repository, opened from under its `/memory`
 * screen or the keyboard: the memories on one side, the index first, each by its name and what
 * it is about, and the one picked on the other, drawn as Markdown. Read only: Open in the
 * editor is the way to change one, as Swarmed is no editor. Nothing is read on a timer: only
 * when the view opens, when a memory is picked, and on Refresh.
 */
export function MemoriesDialog() {
    const project = useStore((state) => state.memoriesOf);
    if (project === null) {
        return null;
    }
    // A key per repository, so one's memories never show under another's name.
    return <MemoriesShown key={project} project={project} />;
}

function MemoriesShown({ project }: { project: string }) {
    const showMemories = useStore((state) => state.showMemories);
    const editor = useStore((state) => state.settings?.editor ?? "code");
    const [asked, setAsked] = useState(0);
    const [picked, setPicked] = useState<string | null>(null);
    // What went wrong with what the user did here: opening a memory, or a link to none. It goes
    // with the next thing they do, and a list that failed to be read shows when it is gone.
    const [problem, setProblem] = useState<string | null>(null);
    const { list, reading, failed } = useMemoryList(project, asked);
    const shown = memoryShown(list, picked);
    const read = useMemoryText(project, shown, asked);
    const subtitle = memoriesReading(list, reading);
    const pick = (file: string) => {
        setPicked(file);
        setProblem(null);
    };
    const refresh = () => {
        setAsked((count) => count + 1);
        setProblem(null);
    };
    const follow = (link: MemoryLink) => {
        if (link.kind === "memory") {
            pick(link.file);
        } else if (link.kind === "missing") {
            setProblem(memoryMissing(link.name));
        }
    };
    const open = () => {
        if (shown !== null) {
            api.memoryOpen(project, shown)
                .then(() => setProblem(null))
                .catch((error: unknown) => setProblem(problemOf(error)));
        }
    };
    return (
        <Dialog
            title={`Memories of ${project}`}
            icon={<MemoryPaths />}
            iconTone="lilac"
            badge={<MemoryCount list={list} />}
            // While the folder is read again the list stays as it is, never dimmed: this says so.
            {...(subtitle === null ? {} : { subtitle })}
            headActions={
                <IconButton label="Refresh" onClick={refresh}>
                    <ReloadIcon />
                </IconButton>
            }
            size="wide"
            fixedHeight={true}
            panes={true}
            closeOnBackdrop={true}
            onClose={() => showMemories(null)}
            problem={problem ?? failed}
            aside={<FolderSaid list={list} />}
            actions={
                <button
                    type="button"
                    className="button button-primary"
                    disabled={shown === null}
                    title={shown === null ? "Pick a memory first" : `Opens ${shown} to change it`}
                    onClick={open}
                >
                    Open in {editorName(editor)}
                </button>
            }
        >
            <div className="issues-main">
                <section className="issues-side" aria-label="Memories">
                    <MemoryRows list={list} reading={reading} shown={shown} onPick={pick} />
                </section>
                <section className="issues-detail" aria-live="polite">
                    <MemoryShown
                        list={list}
                        reading={reading}
                        file={shown}
                        read={read}
                        onFollow={follow}
                    />
                </section>
            </div>
        </Dialog>
    );
}

/** A bookmark over a page: what is kept to be read again. */
function MemoryPaths() {
    return <path d="M4.5 2h7a1 1 0 0 1 1 1v11l-4.5-3-4.5 3V3a1 1 0 0 1 1-1z" />;
}

/** How many memories there are, beside the heading; a skeleton in its place until first read. */
function MemoryCount({ list }: { list: Memories | null }) {
    return (
        <span className="issues-count">
            {list === null ? <Skeleton width="9ch" /> : memoryCount(list)}
        </span>
    );
}

/**
 * Where the memories are kept, at the footer's start; and, where the core worked that out rather
 * than heard it from Claude Code, that it did, and how Swarmed comes to know it. A skeleton in
 * its place until the folder is first read.
 */
function FolderSaid({ list }: { list: Memories | null }) {
    if (list === null) {
        return (
            <p className="memories-folder" aria-hidden="true">
                <Skeleton width="48ch" />
            </p>
        );
    }
    return (
        <p className="memories-folder">
            <span className="mono memories-folder-path" title={list.folder}>
                {list.folder}
            </span>
            {list.guessed && (
                <span className="memories-guessed" title={FOLDER_GUESSED}>
                    {FOLDER_GUESSED}
                </span>
            )}
        </p>
    );
}

interface RowsProps {
    list: Memories | null;
    reading: boolean;
    shown: string | null;
    onPick(file: string): void;
}

/**
 * The memories listed, each its name with what it is about on a line under it. While the folder
 * is first read, skeleton rows as tall as memory rows stand in the list's place.
 */
function MemoryRows({ list, reading, shown, onPick }: RowsProps) {
    if (list === null) {
        // Where the first reading failed, the dialog says why above its footer.
        return reading ? <SkeletonRows /> : <p className="issues-note" />;
    }
    if (list.memories.length === 0) {
        return <p className="issues-note">{NO_MEMORIES}</p>;
    }
    return (
        <ul className="issues-list" aria-busy={reading}>
            {list.memories.map((memory) => (
                <MemoryRow
                    key={memory.file}
                    memory={memory}
                    current={memory.file === shown}
                    onPick={onPick}
                />
            ))}
        </ul>
    );
}

/** Rows as tall as a memory's, in the list's place while the folder is read. */
function SkeletonRows() {
    return (
        <ul className="issues-list issues-list-skeleton" aria-busy={true}>
            {Array.from({ length: SKELETON_ROWS }, (_, at) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: the rows are alike and never move.
                <li key={at} className="issue-item" aria-hidden="true">
                    <span className="issue-row">
                        <span className="issue-row-text">
                            <span className="issue-row-title">
                                <Skeleton width={skeletonWidth(at, 40, 12)} />
                            </span>
                            <span className="issue-row-line">
                                <Skeleton width={skeletonWidth(at, 78, -9)} />
                            </span>
                        </span>
                    </span>
                </li>
            ))}
        </ul>
    );
}

/** One memory of the list: picking it shows it whole. */
function MemoryRow(props: { memory: Memory; current: boolean; onPick(file: string): void }) {
    const { memory, current, onPick } = props;
    const line = memoryLine(memory);
    return (
        <li className="issue-item" data-current={current || undefined}>
            <button
                type="button"
                className="issue-row"
                aria-current={current}
                onClick={() => onPick(memory.file)}
            >
                <span className="issue-row-text">
                    <span className="issue-row-title">{memory.name}</span>
                    <span className={line.file ? "issue-row-line mono" : "issue-row-line"}>
                        {line.said}
                    </span>
                </span>
            </button>
        </li>
    );
}

interface ShownProps {
    list: Memories | null;
    reading: boolean;
    file: string | null;
    read: MemoryRead | null;
    /** Follows a link of the folder's own in this memory, as `memoryLink` reads it. */
    onFollow(link: MemoryLink): void;
}

/**
 * The memory shown, read whole: its name, what it is about, its file, then what it says. A link
 * of the folder's own, as the index has one to each memory, is followed here (`memoryLink`) and
 * never reaches the link's own handler, which would hand it to the browser; a link to the web
 * opens as links do.
 */
function MemoryShown({ list, reading, file, read, onFollow }: ShownProps) {
    const memory = list?.memories.find((one) => one.file === file);
    const followed = (event: MouseEvent<HTMLDivElement>) => {
        const anchor = event.target instanceof Element ? event.target.closest("a") : null;
        if (anchor === null) {
            return;
        }
        const link = memoryLink(anchor.getAttribute("href"), list);
        if (link.kind !== "web") {
            event.preventDefault();
            event.stopPropagation();
            onFollow(link);
        }
    };
    if (memory === undefined) {
        // Nothing to show: the list is first read, could not be, or holds none, as it says.
        return list === null && reading ? <ShownSkeleton /> : null;
    }
    return (
        <article className="memory-detail">
            <header className="issue-detail-head">
                <h3 className="issue-detail-title">{memory.name}</h3>
                {memory.description !== "" && (
                    <p className="memory-description">{memory.description}</p>
                )}
                <p className="issue-detail-line mono">{memory.file}</p>
            </header>
            {/* Only its links are pressed, by the pointer or the keyboard, which clicks them. */}
            <div className="issue-body" onClickCapture={followed}>
                <MemoryText file={memory.file} read={read} />
            </div>
        </article>
    );
}

/** What a memory says after its frontmatter, while it is read, or why it could not be. */
function MemoryText({ file, read }: { file: string; read: MemoryRead | null }) {
    // What was read of another memory is never shown under this one's name.
    if (read === null || read.file !== file) {
        return <TextSkeleton />;
    }
    if (read.failed !== null) {
        return <p className="issues-note">{`${file} could not be read: ${read.failed}`}</p>;
    }
    const body = withoutFrontMatter(read.text);
    if (body.trim() === "") {
        return <p className="issues-note">It says nothing more.</p>;
    }
    return <Markdown text={body} />;
}

/** The detail's room while the folder is first read: a head and a few paragraphs, unread. */
function ShownSkeleton() {
    return (
        <article className="memory-detail" aria-hidden="true">
            <header className="issue-detail-head">
                <span className="issue-detail-title">
                    <Skeleton width="38%" />
                </span>
                <span className="issue-detail-line">
                    <Skeleton width="16ch" />
                </span>
            </header>
            <div className="issue-body">
                <TextSkeleton />
            </div>
        </article>
    );
}

/** Paragraphs of lines in a memory's place while its text is read. */
function TextSkeleton() {
    return (
        <div className="memory-skeleton" aria-busy={true}>
            <span className="unseen">Reading the memory…</span>
            {SKELETON_PARAGRAPHS.map((lines, paragraph) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: the paragraphs never move.
                <p key={paragraph} className="memory-skeleton-paragraph" aria-hidden="true">
                    {Array.from({ length: lines }, (_, at) => (
                        // biome-ignore lint/suspicious/noArrayIndexKey: the lines never move.
                        <span key={at} className="memory-skeleton-line">
                            <Skeleton
                                width={at === lines - 1 ? skeletonWidth(paragraph, 44, 14) : "100%"}
                            />
                        </span>
                    ))}
                </p>
            ))}
        </div>
    );
}

/** The repository's memories as last read, whether they are read now, and why they could not be. */
function useMemoryList(project: string, asked: number) {
    const [list, setList] = useState<Memories | null>(null);
    const [reading, setReading] = useState(true);
    const [failed, setFailed] = useState<string | null>(null);
    // biome-ignore lint/correctness/useExhaustiveDependencies: asked exists to trigger a re-read
    useEffect(() => {
        let current = true;
        setReading(true);
        api.memories(project)
            .then((read) => {
                if (current) {
                    setList(read);
                    setFailed(null);
                }
            })
            .catch((error: unknown) => current && setFailed(problemOf(error)))
            .finally(() => current && setReading(false));
        return () => {
            current = false;
        };
    }, [project, asked]);
    return { list, reading, failed };
}

/** A memory's text as read, or why it could not be. */
type MemoryRead = { file: string; text: string; failed: null } | { file: string; failed: string };

/**
 * The text of memory `file`, read again when another is picked or on Refresh; `null` before
 * anything was. On Refresh, what was read stays until the new reading comes, never dimmed.
 */
function useMemoryText(project: string, file: string | null, asked: number): MemoryRead | null {
    const [read, setRead] = useState<MemoryRead | null>(null);
    // biome-ignore lint/correctness/useExhaustiveDependencies: asked exists to trigger a re-read
    useEffect(() => {
        if (file === null) {
            return;
        }
        let current = true;
        api.memory(project, file)
            .then((text) => current && setRead({ file, text, failed: null }))
            .catch((error: unknown) => current && setRead({ file, failed: problemOf(error) }));
        return () => {
            current = false;
        };
    }, [project, file, asked]);
    return read;
}
