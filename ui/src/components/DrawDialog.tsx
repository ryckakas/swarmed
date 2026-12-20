import {
    type CSSProperties,
    type KeyboardEvent,
    type PointerEvent,
    type ReactNode,
    type RefObject,
    useEffect,
    useLayoutEffect,
    useRef,
    useState,
} from "react";
import { dialogStart } from "../dialogs";
import {
    type Base,
    baseOf,
    begun,
    COLOURS,
    type Colour,
    type Drawing,
    type DrawingSource,
    encodedDrawing,
    extended,
    finished,
    imagePoint,
    originalNote,
    type Paints,
    type Point,
    paint,
    type Shape,
    TOOLS,
    type Tool,
    textSize,
    undone,
    withShape,
} from "../drawing";
import { type DrawingAct, drawingHints, drawingKey, drawingName } from "../hotkeys";
import { imageSource } from "../images";
import { Dialog } from "./Dialog";
import { KeyLine } from "./KeyLine";
import { Segmented } from "./Segmented";
import { Skeleton } from "./Skeleton";

interface Props {
    /** The drawing open in the message box, kept in its draft. */
    drawing: Drawing;
    /** Changes the drawing in the draft; `undefined` closes it, dropping what was drawn. */
    onDrawing(drawing: Drawing | undefined): void;
    /** Reads the attached file a drawing is on, as a `data:` address. */
    read(source: DrawingSource): Promise<string>;
    /** Attaches the drawn version, a PNG or a JPEG, to the draft in place of the drawing. */
    onAttach(image: Base): void;
}

/**
 * Draw on it: an image from the message box with arrows, boxes, black out, a pen and text
 * drawn over it, in colours by the names each palette draws, then attached to the draft
 * (`encodedDrawing`). Shapes are drawn with the pointer; tools, colours, Undo, Attach and Close
 * work by keyboard too (`drawingKey`). Until an attached file is read, a skeleton holds the
 * image's room, so nothing moves once it is there; one that cannot be read leaves the room
 * still and empty, with Close the only way on. For an attached file a line under the image
 * says the original stays attached (`originalNote`): black out hides only a pasted image.
 */
export function DrawDialog({ drawing, onDrawing, read, onAttach }: Props) {
    const [problem, setProblem] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    // Drawing on is trying again: what went wrong attaching is said no more.
    const change = (next: Drawing) => {
        setProblem(null);
        onDrawing(next);
    };
    const base = useBase(drawing, onDrawing, read);
    const { image } = base;
    const stage = useRef<HTMLDivElement>(null);
    const canvas = useRef<HTMLCanvasElement>(null);
    const pointer = usePointer(drawing, change, canvas);
    const typing = useTyping(drawing, change, canvas, stage);
    usePainted(canvas, image, pointer.now ? [...drawing.shapes, pointer.now] : drawing.shapes);
    const { act, onKeyDown } = useActs(drawing, change, canvas);
    const attach = () => {
        if (image === null || drawing.base === null) {
            return;
        }
        setProblem(null);
        setBusy(true);
        drawnImage(image, drawing.shapes)
            .then(onAttach, (error: unknown) => setProblem(said(error)))
            .finally(() => setBusy(false));
    };
    const failed = image === null && base.problem !== null;
    useKeyboardKept(stage, failed);
    return (
        <Dialog
            title="Draw on it"
            size="wide"
            className="draw-dialog"
            onClose={() => onDrawing(undefined)}
            onKeyDown={onKeyDown}
            problem={base.problem ?? problem}
            busy={busy}
            headActions={<DrawingChoices drawing={drawing} onAct={act} />}
            aside={<KeyLine hints={drawingHints()} />}
            actions={
                // Never disabled, so the keyboard starts on it, as on any dialog's main button;
                // it does nothing until the image is there. Left out once it never will be.
                failed ? undefined : (
                    <button type="button" className="button button-primary" onClick={attach}>
                        Attach
                    </button>
                )
            }
        >
            <div className="draw-room">
                <div className="draw-stage" ref={stage} data-tool={drawing.tool}>
                    {image === null && !failed && <Skeleton className="draw-skeleton" />}
                    {/* The image lies under the canvas, which has only the shapes to paint. */}
                    <div
                        className="draw-frame"
                        hidden={image === null}
                        style={{ "--ratio": ratioOf(image) } as CSSProperties}
                    >
                        {image && (
                            <img className="draw-base" src={image.src} alt="" draggable={false} />
                        )}
                        {/* It takes the keyboard when pressed, so the dialog's keys go on working. */}
                        <canvas
                            ref={canvas}
                            className="draw-canvas"
                            tabIndex={0}
                            aria-label="The image, to draw on with the pointer"
                            onPointerDown={(event) =>
                                drawing.tool === "text" ? typing.place(event) : pointer.down(event)
                            }
                            onPointerMove={pointer.move}
                            onPointerUp={pointer.up}
                            onPointerCancel={pointer.cancel}
                        />
                    </div>
                    {typing.field}
                </div>
                <OriginalNote source={drawing.source} />
            </div>
        </Dialog>
    );
}

/**
 * A quiet line under an attached file's image: the original stays attached, so black out hides
 * nothing of it from the agent. Under the image, where it has the room the head's choices take.
 */
function OriginalNote({ source }: { source: DrawingSource }) {
    const note = originalNote(source);
    return note ? <p className="draw-note">{note}</p> : null;
}

/**
 * Once an image cannot be read, Attach goes and Close is the main button: the keyboard, which
 * started on Attach, goes to it, so it stays in the dialog (`dialogStart`).
 */
function useKeyboardKept(stage: RefObject<HTMLDivElement | null>, failed: boolean) {
    useEffect(() => {
        const dialog = stage.current?.closest("dialog");
        if (failed && dialog && !dialog.contains(document.activeElement)) {
            dialogStart((selector) => dialog.querySelector<HTMLElement>(selector))?.focus();
        }
    }, [stage, failed]);
}

/** What the tools, the colours and Undo do, by pointer and by the dialog's keys. */
function useActs(
    drawing: Drawing,
    onDrawing: (drawing: Drawing) => void,
    canvas: RefObject<HTMLCanvasElement | null>,
) {
    const act = (what: DrawingAct) => {
        if (what !== "undo") {
            onDrawing({ ...drawing, ...what });
            return;
        }
        onDrawing({ ...drawing, shapes: undone(drawing.shapes) });
        // Undo is disabled once nothing is left: the keyboard stays in the dialog.
        if (drawing.shapes.length <= 1 && document.activeElement?.closest(".draw-choices")) {
            canvas.current?.focus();
        }
    };
    const onKeyDown = (event: KeyboardEvent<HTMLDialogElement>) => {
        const field = event.target instanceof HTMLInputElement;
        const what = event.nativeEvent.isComposing ? null : drawingKey(event, field);
        if (what !== null) {
            event.preventDefault();
            act(what);
        }
    };
    return { act, onKeyDown };
}

/** The tools, the colours and Undo, in the dialog's head. */
function DrawingChoices({ drawing, onAct }: { drawing: Drawing; onAct(what: DrawingAct): void }) {
    const tools = TOOLS.map((tool): [string, ReactNode] => [
        tool,
        <>
            <ToolIcon tool={tool} />
            {drawingName(tool)}
        </>,
    ]);
    const colours = COLOURS.map((colour): [string, ReactNode] => [
        colour,
        <>
            <span className="draw-swatch" data-colour={colour} aria-hidden="true" />
            {drawingName(colour)}
        </>,
    ]);
    return (
        <span className="draw-choices">
            <Segmented
                label="Tool"
                value={drawing.tool}
                onChange={(tool) => onAct({ tool: tool as Tool })}
                options={tools}
            />
            <Segmented
                label="Colour"
                value={drawing.colour}
                onChange={(colour) => onAct({ colour: colour as Colour })}
                options={colours}
            />
            <button
                type="button"
                className="button"
                disabled={drawing.shapes.length === 0}
                onClick={() => onAct("undo")}
            >
                Undo
            </button>
        </span>
    );
}

/** Each tool's icon, drawn as `IconButton`'s are, on 16 by 16. */
function ToolIcon({ tool }: { tool: Tool }) {
    const paths: Record<Tool, ReactNode> = {
        arrow: <path d="M3 13 13 3M7.5 3H13v5.5" />,
        box: <rect x="2.5" y="3.5" width="11" height="9" rx="1" />,
        blackout: <rect x="2.5" y="4.5" width="11" height="7" rx="1" className="draw-filled" />,
        pen: <path d="M2.5 12c2-4 3.5-6 5-6s1 4 2.5 4 2-2.5 3.5-5" />,
        text: <path d="M3.5 3.5h9M8 3.5v9.5" />,
    };
    return (
        <svg className="draw-tool-icon" viewBox="0 0 16 16" aria-hidden="true">
            {paths[tool]}
        </svg>
    );
}

/**
 * The image the drawing is on, once it is loaded to draw: read first, for an attached file,
 * into the drawing as it stands by then. What cannot be read is the dialog's problem for good.
 */
function useBase(
    drawing: Drawing,
    onDrawing: (drawing: Drawing) => void,
    read: (source: DrawingSource) => Promise<string>,
) {
    const [problem, setProblem] = useState<string | null>(null);
    useRead(drawing, onDrawing, read, setProblem);
    const image = useLoaded(drawing.base, setProblem);
    return { image, problem };
}

/** Reads the attached file a drawing is on, once, into the drawing as it stands by then. */
function useRead(
    drawing: Drawing,
    onDrawing: (drawing: Drawing) => void,
    read: (source: DrawingSource) => Promise<string>,
    setProblem: (problem: string) => void,
) {
    // The drawing as it stands, for a read that ends after the render that started it.
    const latest = useRef({ drawing, onDrawing });
    latest.current = { drawing, onDrawing };
    const { base, source } = drawing;
    const unread = base === null;
    // biome-ignore lint/correctness/useExhaustiveDependencies: read once, for the drawing open
    useEffect(() => {
        if (!unread) {
            return;
        }
        let current = true;
        read(source).then(
            (address) => {
                const found = baseOf(address);
                if (!current) {
                    return;
                }
                if (found === null) {
                    setProblem(
                        "This image cannot be drawn on: agents read only PNG, JPEG, GIF and WebP images",
                    );
                } else {
                    latest.current.onDrawing({ ...latest.current.drawing, base: found });
                }
            },
            (error: unknown) => current && setProblem(said(error)),
        );
        return () => {
            current = false;
        };
    }, [unread]);
}

/**
 * `base` loaded to draw on, once it is; given only for the base it was loaded from, never an
 * image drawn on before, as another box's.
 */
function useLoaded(base: Base | null, setProblem: (problem: string) => void) {
    const [loaded, setLoaded] = useState<{ data: string; image: HTMLImageElement } | null>(null);
    const data = base?.data;
    // biome-ignore lint/correctness/useExhaustiveDependencies: loaded again only for another image
    useEffect(() => {
        if (base === null) {
            return;
        }
        let current = true;
        const image = new Image();
        image.onload = () => current && setLoaded({ data: base.data, image });
        image.onerror = () => current && setProblem("This image could not be read");
        image.src = imageSource(base);
        return () => {
            current = false;
        };
    }, [data]);
    return loaded !== null && loaded.data === data ? loaded.image : null;
}

/** How wide the image is for its height, which the canvas is shown at. */
function ratioOf(image: HTMLImageElement | null): number {
    return image && image.naturalHeight > 0 ? image.naturalWidth / image.naturalHeight : 1;
}

/**
 * Paints `shapes` on the canvas, at the image's own size, as they change: only the shapes, on
 * a clear canvas laid over the image, so that a large image is not painted again at each move.
 */
function usePainted(
    canvas: RefObject<HTMLCanvasElement | null>,
    image: HTMLImageElement | null,
    shapes: Shape[],
) {
    useLayoutEffect(() => {
        const element = canvas.current;
        const context = element?.getContext("2d");
        if (!(element && context && image)) {
            return;
        }
        if (element.width !== image.naturalWidth || element.height !== image.naturalHeight) {
            element.width = image.naturalWidth;
            element.height = image.naturalHeight;
        }
        paint(context, null, shapes, paintsNow());
    }, [canvas, image, shapes]);
}

/** Where on the image, in its own pixels, a pointer event on the canvas is. */
function pointOn(event: { clientX: number; clientY: number }, element: HTMLCanvasElement): Point {
    const box = element.getBoundingClientRect();
    const at = { x: event.clientX - box.left, y: event.clientY - box.top };
    const image = { width: element.width, height: element.height };
    return imagePoint(at, { width: box.width, height: box.height }, image);
}

/**
 * Drawing a shape with the pointer: begun where it goes down, drawn on as it moves, and added
 * to the drawing as it is let go of, unless it has no size. Only the shape being drawn is the
 * dialog's own; once let go of it is in the draft.
 */
function usePointer(
    drawing: Drawing,
    onDrawing: (drawing: Drawing) => void,
    canvas: RefObject<HTMLCanvasElement | null>,
) {
    const [now, setNow] = useState<Shape | null>(null);
    // The shape as it stands: two moves before a render each add their point, and a let go
    // straight after a move keeps it.
    const latest = useRef<Shape | null>(null);
    const drawn = (shape: Shape | null) => {
        latest.current = shape;
        setNow(shape);
    };
    const at = (event: PointerEvent<HTMLCanvasElement>) =>
        canvas.current ? pointOn(event, canvas.current) : null;
    return {
        now,
        down: (event: PointerEvent<HTMLCanvasElement>) => {
            const point = at(event);
            const { tool, colour } = drawing;
            if (event.button !== 0 || point === null || tool === "text") {
                return;
            }
            event.currentTarget.setPointerCapture(event.pointerId);
            drawn(begun(tool, colour, point));
        },
        move: (event: PointerEvent<HTMLCanvasElement>) => {
            const point = at(event);
            const shape = latest.current;
            if (shape !== null && point !== null) {
                drawn(extended(shape, point));
            }
        },
        up: () => {
            const shape = latest.current;
            if (shape !== null) {
                onDrawing({ ...drawing, shapes: withShape(drawing.shapes, finished(shape)) });
                drawn(null);
            }
        },
        cancel: () => drawn(null),
    };
}

/** Text being typed onto the image: where it goes, in the image and on screen. */
interface Typed {
    at: Point;
    left: number;
    top: number;
    /** How wide the field may be, to the stage's right edge, so it stays inside it. */
    room: number;
    /** How tall the text is shown, so that it looks as it will once drawn. */
    size: number;
    text: string;
}

/**
 * Typing text onto the image: a field laid over where the canvas was pressed. Enter, or a
 * press anywhere else, adds the text to the drawing; Esc drops it, leaving the dialog open.
 */
function useTyping(
    drawing: Drawing,
    onDrawing: (drawing: Drawing) => void,
    canvas: RefObject<HTMLCanvasElement | null>,
    stage: RefObject<HTMLDivElement | null>,
) {
    const [typed, setTyped] = useState<Typed | null>(null);
    // What is typed as it stands, for a blur that comes after the field is gone.
    const open = useRef<Typed | null>(null);
    open.current = typed;
    const done = (keep: boolean) => {
        const text = open.current;
        open.current = null;
        setTyped(null);
        if (keep && text) {
            const shape = finished({
                tool: "text",
                colour: drawing.colour,
                at: text.at,
                text: text.text,
            });
            onDrawing({ ...drawing, shapes: withShape(drawing.shapes, shape) });
        }
    };
    const place = (event: PointerEvent<HTMLCanvasElement>) => {
        const element = canvas.current;
        const room = stage.current?.getBoundingClientRect();
        if (!(element && room) || event.button !== 0) {
            return;
        }
        // The press would take the keyboard from the field about to be laid there.
        event.preventDefault();
        done(true);
        const shown = element.getBoundingClientRect().width / element.width;
        const size = textSize({ width: element.width, height: element.height }) * shown;
        const left = event.clientX - room.left;
        const top = event.clientY - room.top;
        const at = pointOn(event, element);
        setTyped({ at, left, top, room: room.width - left, size, text: "" });
    };
    const field = typed && (
        <input
            className="draw-text"
            aria-label="Text to write on the image"
            // biome-ignore lint/a11y/noAutofocus: laid where the image was pressed, to type into
            autoFocus
            value={typed.text}
            data-colour={drawing.colour}
            style={{
                left: typed.left,
                top: typed.top,
                maxWidth: typed.room,
                fontSize: typed.size,
            }}
            onChange={(event) => setTyped({ ...typed, text: event.target.value })}
            onBlur={() => done(true)}
            onKeyDown={(event) => {
                if (onTypingKey(event, done)) {
                    // The field goes: the keyboard goes back to the image, in the dialog.
                    canvas.current?.focus();
                }
            }}
        />
    );
    return { place, field };
}

/** Enter keeps the text; Esc drops it and is kept from closing the dialog. Whether either was. */
function onTypingKey(event: KeyboardEvent<HTMLInputElement>, done: (keep: boolean) => void) {
    if (event.nativeEvent.isComposing || !(event.key === "Enter" || event.key === "Escape")) {
        return false;
    }
    event.preventDefault();
    event.stopPropagation();
    done(event.key === "Enter");
    return true;
}

/** The colours as this palette draws them, and the window's face, read as painting starts. */
function paintsNow(): Paints {
    const style = getComputedStyle(document.documentElement);
    const value = (name: string, otherwise: string) =>
        style.getPropertyValue(name).trim() || otherwise;
    const colours = Object.fromEntries(
        COLOURS.map((colour) => [colour, value(`--${colour}`, "#e07d6c")]),
    ) as Record<Colour, string>;
    return { colours, font: value("--font-ui", "system-ui, sans-serif") };
}

/**
 * The drawn version to attach: the image and its shapes painted at the image's full size on a
 * canvas of its own, then made into a PNG, or a JPEG where that is too large (`encodedDrawing`).
 */
function drawnImage(image: HTMLImageElement, shapes: Shape[]): Promise<Base> {
    const element = document.createElement("canvas");
    element.width = image.naturalWidth;
    element.height = image.naturalHeight;
    const context = element.getContext("2d");
    if (context === null) {
        return Promise.reject(new Error("The drawing could not be painted"));
    }
    paint(context, image, shapes, paintsNow());
    return encodedDrawing((type, quality) =>
        encoded(type === "image/jpeg" ? onWhite(element) : element, type, quality),
    );
}

/** The bytes of what `element` holds, as an image file of `type`. */
async function encoded(
    element: HTMLCanvasElement,
    type: string,
    quality: number | undefined,
): Promise<Uint8Array> {
    const blob = await new Promise<Blob | null>((done) => element.toBlob(done, type, quality));
    if (blob === null) {
        throw new Error("The drawing could not be made into an image");
    }
    return new Uint8Array(await blob.arrayBuffer());
}

/** `element` laid on white, for a JPEG, which shows nothing through: what was clear stays light. */
function onWhite(element: HTMLCanvasElement): HTMLCanvasElement {
    const white = document.createElement("canvas");
    white.width = element.width;
    white.height = element.height;
    const context = white.getContext("2d");
    if (context !== null) {
        context.fillStyle = "#fff";
        context.fillRect(0, 0, white.width, white.height);
        context.drawImage(element, 0, 0);
    }
    return white;
}

/** What went wrong, in the core's words, as a sentence. */
function said(error: unknown): string {
    const text = String(error).replace(/^Error: /, "");
    return text.charAt(0).toUpperCase() + text.slice(1);
}
