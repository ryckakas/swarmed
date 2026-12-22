import { useEffect, useState } from "react";
import { api } from "../api";
import { type DrawingSource, drawableFile } from "../drawing";
import { imageSource, isPastedImage, type PastedImage } from "../images";
import { keptImage } from "../keptImages";
import { useStore } from "../store";
import { fileName } from "../transcript";
import { useImageFolder } from "../usePastedImages";
import { macOnly, onMacOnly } from "./OnTheMac";

interface Props {
    files: string[];
    /** Given where a file can be taken off again, as in a message still being written. */
    onRemove?: (file: string) => void;
    /** The session the files go to: those pasted into it show as the images they are. */
    sessionId?: number | undefined;
    /** Images pasted into a message still being written, not kept anywhere yet. */
    images?: PastedImage[];
    onRemoveImage?: (image: PastedImage) => void;
    /**
     * Given where an image can be drawn on before it goes, as in the message box: a pasted one,
     * one pasted into the session before, or one in the task's `worktree` (`drawableFile`).
     */
    onDraw?: ((source: DrawingSource) => void) | undefined;
    /** The worktree of the session's task, whose images can be drawn on; none for a new task. */
    worktree?: string | null;
}

/**
 * Files the user points the agent at: each by its name, with its whole path on hover, except
 * images pasted into the session, which show as small images. Pressing a kept one opens it in
 * the system's viewer. Where drawing is offered, an image chip has Draw on it over its lower
 * corner, and a file that can be drawn on has it in place of its icon, so nothing moves.
 */
export function FileChips(props: Props) {
    const { files, onRemove, sessionId, images = [], onRemoveImage, onDraw } = props;
    const folder = useImageFolder(sessionId);
    if (files.length === 0 && images.length === 0) {
        return null;
    }
    // Drawn on once read: a kept image as the session's, else from the worktree.
    const drawOn = (file: string) => {
        const kept = isPastedImage(file, folder);
        const reads = kept ? "session_image" : "session_worktree_image";
        return onDraw && !onMacOnly(reads) && drawableFile(file, props.worktree ?? null, folder)
            ? () => onDraw({ file, kept })
            : undefined;
    };
    return (
        <ul className="file-chips" aria-label="Attached files">
            {files.map((file) =>
                sessionId !== undefined && isPastedImage(file, folder) ? (
                    <KeptImage
                        key={file}
                        sessionId={sessionId}
                        file={file}
                        onRemove={onRemove && (() => onRemove(file))}
                        onDraw={drawOn(file)}
                    />
                ) : (
                    <FileChip
                        key={file}
                        file={file}
                        onRemove={onRemove && (() => onRemove(file))}
                        onDraw={drawOn(file)}
                    />
                ),
            )}
            {images.map((image) => (
                <li key={`pasted-${image.key}`} className="image-chip" title="Pasted image">
                    <img src={imageSource(image)} alt="Pasted" />
                    {onRemoveImage && (
                        <Remove name="pasted image" onRemove={() => onRemoveImage(image)} />
                    )}
                    {onDraw && (
                        <DrawOnIt
                            name="pasted image"
                            onDraw={() => onDraw({ pasted: image.key })}
                        />
                    )}
                </li>
            ))}
        </ul>
    );
}

/** Draw on it, for an image a message still being written holds. */
function DrawOnIt({
    name,
    onDraw,
    inPlace,
}: {
    name: string;
    onDraw: () => void;
    inPlace?: boolean;
}) {
    return (
        <button
            type="button"
            className={inPlace ? "chip-draw chip-draw-in-place" : "chip-draw"}
            aria-label={`Draw on ${name}`}
            title="Draw on it: arrows, boxes, black out, a pen and text"
            onMouseDown={(event) => event.preventDefault()}
            onClick={onDraw}
        >
            <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d="M10.5 2.8 13.2 5.5 6 12.7 2.8 13.2 3.3 10z" />
            </svg>
        </button>
    );
}

/** The × that takes a file off a message still being written. */
function Remove({ name, onRemove }: { name: string; onRemove: () => void }) {
    return (
        <button
            type="button"
            className="chip-remove"
            aria-label={`Remove ${name}`}
            title="Remove"
            // Leaves the focus where the text is, so the box it is in stays open and typed in.
            onMouseDown={(event) => event.preventDefault()}
            onClick={onRemove}
        >
            ×
        </button>
    );
}

interface FileChipProps {
    file: string;
    onRemove: (() => void) | undefined;
    onDraw?: (() => void) | undefined;
}

function FileChip({ file, onRemove, onDraw }: FileChipProps) {
    return (
        <li className="file-chip" title={file}>
            {onDraw ? (
                <DrawOnIt name={fileName(file)} onDraw={onDraw} inPlace />
            ) : (
                <svg viewBox="0 0 16 16" aria-hidden="true">
                    <path d="M4 1.8h5l3 3v9.4H4z" />
                    <path d="M9 1.8v3h3" />
                </svg>
            )}
            <span>{fileName(file)}</span>
            {onRemove && <Remove name={fileName(file)} onRemove={onRemove} />}
        </li>
    );
}

/**
 * An image pasted into the session and kept as its file. It takes its room at once, so that the
 * transcript does not move once it is read; one that cannot be read shows as the file it is.
 */
function KeptImage(props: FileChipProps & { sessionId: number }) {
    const { sessionId, file, onRemove, onDraw } = props;
    const [source, setSource] = useState<string | null>(null);
    const [gone, setGone] = useState(false);
    useEffect(() => {
        let current = true;
        keptImage(sessionId, file, api.sessionImage).then(
            (found) => current && setSource(found),
            () => current && setGone(true),
        );
        return () => {
            current = false;
        };
    }, [sessionId, file]);
    if (gone) {
        return <FileChip file={file} onRemove={onRemove} />;
    }
    const open = () => void api.sessionImageOpen(sessionId, file).catch(useStore.getState().report);
    return (
        <li className="image-chip" title={`${fileName(file)}: open it in the viewer`}>
            <button
                type="button"
                className="image-open"
                aria-label={`Open ${fileName(file)}`}
                onClick={open}
                {...macOnly("session_image_open")}
            >
                {source && <img src={source} alt={fileName(file)} />}
            </button>
            {onRemove && <Remove name={fileName(file)} onRemove={onRemove} />}
            {onDraw && <DrawOnIt name={fileName(file)} onDraw={onDraw} />}
        </li>
    );
}
