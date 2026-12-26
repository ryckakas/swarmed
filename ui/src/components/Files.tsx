import { useCallback, useEffect, useState } from "react";
import { api } from "../api";
import type { FileListing, Project, Task } from "../api/types";
import { type FileRow, fileRows, leftOut, opensInEditor, toggled } from "../files";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { FileView } from "./FileView";
import { EditorIcon } from "./IconButton";

/**
 * The files of a task's worktree: folders unfold in place, pressing a file shows it in the
 * panel (`FileView`), and the icon at the end of its row opens it in the user's editor. A
 * folder is read when it is first unfolded, and all that are shown again on Refresh. While a
 * file is shown the list stays, hidden, so the way back finds its folds and its scroll as they
 * were. Which file is shown is kept by the store, so it outlasts a visit to another tab.
 */
export function Files({ project, task }: { project: Project; task: Task }) {
    const words = useWords();
    const report = useStore((state) => state.report);
    const [listings, setListings] = useState<Record<string, FileListing | undefined>>({});
    const [unfolded, setUnfolded] = useState<ReadonlySet<string>>(new Set());
    // In the store, so going to another tab of the panel and back finds the file still shown.
    const shown = useStore((state) => state.fileShown[task.id] ?? null);
    const showFile = useStore((state) => state.showFile);
    const read = useCallback(
        (dir: string) =>
            api
                .taskFiles(project.name, task.name, dir)
                .then((listing) => setListings((held) => ({ ...held, [dir]: listing })))
                .catch(report),
        [project.name, task.name, report],
    );
    useEffect(() => void read(""), [read]);

    const openFile = (path: string) =>
        void api.taskOpenFile(project.name, task.name, path).catch(report);
    const press = (row: FileRow) => {
        if (!row.dir) {
            return showFile(task.id, row.path);
        }
        setUnfolded(toggled(unfolded, row.path));
        if (!row.open) {
            void read(row.path);
        }
    };
    const refresh = () => {
        void read("");
        for (const dir of unfolded) {
            void read(dir);
        }
    };
    const rows = fileRows(listings, unfolded);
    return (
        <>
            <section className="changes" aria-label={words.files} hidden={shown !== null}>
                <div className="changes-head">
                    <span className="changes-totals file-root" title={task.worktree_path}>
                        {task.worktree_path}
                    </span>
                    <button type="button" className="changes-refresh" onClick={refresh}>
                        Refresh
                    </button>
                </div>
                <div className="changes-scroll">
                    {rows.map((row) => (
                        <FileLine
                            key={row.path}
                            row={row}
                            onPress={() => press(row)}
                            onOpenFile={() => openFile(row.path)}
                            more={leftOut(listings[row.path])}
                        />
                    ))}
                    {listings[""] && rows.length === 0 && (
                        <p className="changes-note">{words.noFiles}</p>
                    )}
                    {leftOut(listings[""]) && (
                        <p className="changes-note">{leftOut(listings[""])}</p>
                    )}
                </div>
            </section>
            {shown !== null && (
                <FileView
                    key={shown}
                    project={project}
                    task={task}
                    path={shown}
                    onBack={() => showFile(task.id, null)}
                    onOpenFile={() => openFile(shown)}
                />
            )}
        </>
    );
}

interface LineProps {
    row: FileRow;
    /** Unfolds a folder, or shows a file. */
    onPress(): void;
    /** Opens a file in the user's editor. */
    onOpenFile(): void;
    /** What an unfolded folder leaves out, if it holds more than are listed. */
    more: string | null;
}

function FileLine({ row, onPress, onOpenFile, more }: LineProps) {
    const indent = { paddingLeft: `calc(var(--space-3) + ${row.depth} * var(--space-4))` };
    return (
        <>
            {/* Two buttons side by side, as a changed file's: one button cannot hold another. */}
            <div className="change-line file-line">
                <button
                    type="button"
                    className="file-row"
                    style={indent}
                    aria-expanded={row.dir ? row.open : undefined}
                    title={row.path}
                    onClick={onPress}
                >
                    {row.dir ? (
                        <svg
                            className="file-chevron"
                            viewBox="0 0 10 10"
                            aria-hidden="true"
                            data-open={row.open}
                        >
                            <path d="M3.5 1.5 7 5 3.5 8.5" />
                        </svg>
                    ) : (
                        <span className="file-row-gap" />
                    )}
                    <span className={row.dir ? "file-row-name file-row-dir" : "file-row-name"}>
                        {row.name}
                    </span>
                </button>
                {row.dir ? (
                    // Every row ends at the same edge, so a long name is cut at the same place.
                    <span className="change-open-gap" />
                ) : (
                    <button
                        type="button"
                        className="change-open"
                        aria-label={opensInEditor(row.path)}
                        title={opensInEditor(row.path)}
                        onClick={onOpenFile}
                    >
                        <svg viewBox="0 0 16 16" aria-hidden="true">
                            <EditorIcon />
                        </svg>
                    </button>
                )}
            </div>
            {row.open && more && (
                <p className="changes-note" style={indent}>
                    {more}
                </p>
            )}
        </>
    );
}
