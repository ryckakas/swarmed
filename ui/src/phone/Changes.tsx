import {
    memo,
    type ReactNode,
    useCallback,
    useContext,
    useLayoutEffect,
    useMemo,
    useRef,
} from "react";
import { useShallow } from "zustand/react/shallow";
import type { FileChange, Session, Turn } from "../api/types";
import { Counts, KIND_MARK, TurnNotes, TurnPicker } from "../components/Changes";
import { HostAway } from "../components/NeedsHost";
import { OnTheMac } from "../components/OnTheMac";
import { Segmented } from "../components/Segmented";
import { Skeleton } from "../components/Skeleton";
import { splitPath } from "../diff";
import { filesByRepository, type MemberTask } from "../groups";
import type { RequestItem } from "../pending";
import { skeletonWidth } from "../skeleton";
import { useStore } from "../store";
import { turnNotes, turnOptions } from "../turnChanges";
import { type ChangesRead, type Shown, sourceKey } from "../useChanges";
import { useWords } from "../useWords";
import { commentsSaid } from "./lots";
import { useMovedBy } from "./useHold";
import type { Listed } from "./useListed";
import "./changes.css";

interface FilesProps {
    session: Session;
    listed: Listed;
}

interface Props extends FilesProps {
    /** What the agent asks, docked under the list, whose last rows it covers. */
    asked: RequestItem[];
}

/**
 * The files the session's task has changed, or one of its turns did, each opening over the
 * conversation (`FilePage`): no diff is read before that. What is chosen, said and counted is the
 * window's (`components/Changes.tsx`), a group's task one repository at a time (`GroupChanges`).
 *
 * The list is read again after every tool call and has no limit. So its rows are of one height and
 * drawn again only where they changed, and the second tap of a double tap opens no other file than
 * the first one was meant for.
 */
export function Changes({ session, listed, asked }: Props) {
    const words = useWords();
    const { members, turns, shown } = listed;
    useMovedBy(useHeld(listed, asked));
    return (
        <section className="phone-scroll phone-changes" aria-label={words.changes}>
            {/* There for a session with no turns too, or the list would move once that is known. */}
            <div className="phone-changes-of">
                {turns?.length === 0 ? (
                    <p>{turnOptions([], words.terms.task)[0]?.[1]}</p>
                ) : (
                    <TurnPicker sessionId={session.id} turns={turns} shown={shown} />
                )}
            </div>
            {members && shown === null && (
                <Repositories session={session} members={members} shown={listed.repository} />
            )}
            <Files session={session} listed={listed} />
            <OnTheMac
                said="Committing, pushing, the pull request and browsing files are in Swarmed on the Mac."
                className="phone-changes-end"
            />
        </section>
    );
}

/**
 * What the list holds, in words, which are others whenever something else can have come under a
 * finger on it: what stands over the rows, the rows, and what is `asked`, as that covers some.
 */
function useHeld({ source, turns, shown, read }: Listed, asked: RequestItem[]): string {
    const turn = turnOf(shown);
    const said = useMemo(() => {
        if (read === null || typeof read === "string") {
            return read;
        }
        const notes = turn ? turnNotes(turn, read.skipped, read.ended) : [];
        return [...notes, ...read.files.map(({ path }) => path)].join("\n");
    }, [read, turn]);
    const from = source === null ? "" : sourceKey(source);
    const over = asked.map(({ requestId }) => requestId).join(" ");
    return [from, turns === null, read === null, said, over].join("\n");
}

/** The turn whose changes are shown, if it is one's and known. */
function turnOf(shown: Shown): Turn | null {
    return shown === null || shown === "reading" ? null : shown.turn;
}

/** Whose changes are shown, of a group's repositories: each with how many comments wait there. */
function Repositories(props: { session: Session; members: MemberTask[]; shown: string }) {
    const { session, members, shown } = props;
    const words = useWords();
    const showOnPhone = useStore((state) => state.showOnPhone);
    const counts = useStore(
        useShallow((state) => members.map(({ task }) => state.reviews[task.id]?.length ?? 0)),
    );
    return (
        <div className="phone-changes-in">
            <Segmented
                label={`Whose changes to show: which ${words.terms.repository}`}
                value={shown}
                onChange={(repository) => showOnPhone(session.id, { repository })}
                options={members.map(({ repository }, at) => [
                    repository.name,
                    <>
                        {repository.name}
                        <Commented key="count" count={counts[at] ?? 0} />
                    </>,
                ])}
            />
        </div>
    );
}

/** How many comments are not sent there yet, as a number; nothing for none. */
export function Commented({ count }: { count: number }) {
    if (count === 0) {
        return null;
    }
    return (
        <>
            <span className="phone-commented" aria-hidden="true">
                {count}
            </span>
            <span className="unseen">, {commentsSaid(count)} not sent</span>
        </>
    );
}

/** The files, after what is said of a turn; why there are none, or their room while first read. */
function Files({ session, listed }: FilesProps) {
    const { task, members, shown, read } = listed;
    const words = useWords();
    const away = useContext(HostAway);
    if (read === null) {
        return <ReadingFiles />;
    }
    if (typeof read === "string") {
        return (
            <p className="changes-note changes-error">
                {away
                    ? "These changes were not loaded yet. They are once the Mac can be reached again."
                    : read}
            </p>
        );
    }
    const turn = turnOf(shown);
    return (
        <>
            {turn && <TurnNotes turn={turn} skipped={read.skipped} ended={read.ended} />}
            {read.files.length === 0 && (
                <p className="changes-note">
                    {turn ? "This turn changed no files." : words.noChanges(task.base_ref)}
                </p>
            )}
            <FileRows
                session={session}
                listed={listed}
                files={read.files}
                members={turn ? members : null}
            />
        </>
    );
}

/** How many rows of skeleton hold the list's room while it is first read. */
const READING_ROWS = 5;

/** Rows as tall as a changed file's, in the list's place while it is first read. */
function ReadingFiles() {
    const words = useWords();
    return (
        <div aria-busy={true}>
            <p className="unseen">{words.readingChanges}</p>
            {Array.from({ length: READING_ROWS }, (_, at) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: the rows are alike and never move.
                <div key={at} className="phone-row phone-file-row" aria-hidden="true">
                    <span className="phone-row-text">
                        <span className="phone-row-title">
                            <Skeleton width={skeletonWidth(at, 30, 12)} />
                        </span>
                        <span className="phone-row-note">
                            <Skeleton width={skeletonWidth(at, 40, 9)} />
                        </span>
                    </span>
                    <span className="counts">
                        <Skeleton width="7ch" />
                    </span>
                </div>
            ))}
        </div>
    );
}

interface RowsProps extends FilesProps {
    files: ChangesRead["files"];
    /** A group's repositories, whose names stand over their files; `null` for one list. */
    members: MemberTask[] | null;
}

function FileRows({ session, listed, files, members }: RowsProps) {
    const { task, source } = listed;
    const words = useWords();
    // By path, and the very same until one of them is another: not with every letter typed.
    const commented = useStore(
        useShallow((state) => {
            const counts: Record<string, number> = {};
            for (const { path } of state.reviews[task.id] ?? []) {
                counts[path] = (counts[path] ?? 0) + 1;
            }
            return counts;
        }),
    );
    const onOpen = useLatest((path: string) => {
        if (source !== null) {
            const file = { taskId: task.id, source, path, at: null };
            useStore.getState().showOnPhone(session.id, { file });
        }
    });
    const row = (file: FileChange, shown: string): ReactNode => (
        <FileRow
            key={file.path}
            path={file.path}
            shown={shown}
            kind={file.kind}
            added={file.added}
            removed={file.removed}
            comments={commented[file.path] ?? 0}
            onOpen={onOpen}
        />
    );
    if (members === null) {
        return files.map((file) => row(file, file.path));
    }
    return filesByRepository(files, members).map((of) => (
        <section key={of.repository ?? ""}>
            <h2 className="phone-changes-name">
                {of.repository ?? `Outside every ${words.terms.repository}`}
            </h2>
            {of.files.map(({ file, shown }) => row(file, shown))}
        </section>
    ));
}

/** `does` as it was last drawn, by a function that stays the same: what is given it is not drawn again. */
function useLatest<T>(does: (given: T) => void): (given: T) => void {
    const latest = useRef(does);
    useLayoutEffect(() => {
        latest.current = does;
    });
    return useCallback((given: T) => latest.current(given), []);
}

interface RowProps extends Pick<FileChange, "path" | "kind" | "added" | "removed"> {
    /** Its path as shown: without its repository's folder, under that repository's name. */
    shown: string;
    /** How many comments on it are not sent yet. */
    comments: number;
    onOpen(path: string): void;
}

/** One changed file: its name, and its folder on a line that is there without one as well. */
const FileRow = memo(function FileRow(props: RowProps) {
    const { path, shown, kind, added, removed, comments, onOpen } = props;
    const { folder, name } = splitPath(shown);
    return (
        <button
            type="button"
            className="phone-row phone-file-row"
            data-kind={kind}
            onClick={() => onOpen(path)}
        >
            <span className={`change-kind change-${kind}`} aria-hidden="true">
                {KIND_MARK[kind]}
            </span>
            <span className="phone-row-text">
                <span className="phone-row-title">
                    {name}
                    <span className="unseen">, {kind}</span>
                </span>
                <span className="phone-row-note phone-file-folder">
                    {/* Kept left to right inside the right-to-left box that cuts the path's start. */}
                    <bdi>{folder}</bdi>
                </span>
            </span>
            <Commented count={comments} />
            <Counts added={added} removed={removed} />
        </button>
    );
});
