// Drawing on an image in the message box before it goes: arrows, boxes, black out, a pen and
// text over a pasted or attached image, whose drawn version goes into the draft as one more
// pasted image (`images.ts`). The open drawing is part of the draft (`sending.ts`), so it is
// kept, put back and forgotten as the rest of the draft is, in memory only. Shapes are kept in
// the image's own pixels, so they land where they were drawn at any size the image is shown at.
// Everything here is pure and tested but `paint`, the one place shapes become pixels.

import type { Project } from "./api/types";
import {
    checkImage,
    type ImageFormat,
    isPastedImage,
    MAX_IMAGE_MB,
    type PastedImage,
    toBase64,
    withImages,
} from "./images";
import { findSession, findSessionHome } from "./tree";

/** What draws: an arrow, a box, a box filled black, a free line, or a line of text. */
export type Tool = "arrow" | "box" | "blackout" | "pen" | "text";

/** The tools in the order they are offered. */
export const TOOLS: readonly Tool[] = ["arrow", "box", "blackout", "pen", "text"];

/**
 * A colour by its name, which every palette draws in its own way: resolved to a value only when
 * painting. Black out is no colour of these: it is always black.
 */
export type Colour = "clay" | "pollen" | "moss" | "sky" | "lilac";

/** The colours in the order they are offered, and by the keys 1 to 5. */
export const COLOURS: readonly Colour[] = ["clay", "pollen", "moss", "sky", "lilac"];

/** What black out fills with, the same in every palette, so nothing shows through. */
export const BLACKOUT = "#000";

/** A point in the image's own pixels. */
export interface Point {
    x: number;
    y: number;
}

/** How large an image, or the room it is shown in, is. */
export interface Size {
    width: number;
    height: number;
}

/** One thing drawn, by its tool, in the image's own pixels. */
export type Shape =
    | { tool: "arrow" | "box"; colour: Colour; from: Point; to: Point }
    | { tool: "blackout"; from: Point; to: Point }
    | { tool: "pen"; colour: Colour; points: Point[] }
    | { tool: "text"; colour: Colour; at: Point; text: string };

/** The image drawn on, as a pasted one is held. */
export interface Base {
    format: ImageFormat;
    data: string;
}

/**
 * What is drawn on: an image pasted into the draft, by its key, which the drawn version takes
 * the place of; or an attached file, which stays, the drawn version going beside it. A `kept`
 * file is an image pasted into the session before, read from its folder; any other is a file
 * of the task's worktree.
 */
export type DrawingSource = { pasted: number } | { file: string; kept: boolean };

/** A drawing open in the message box. */
export interface Drawing {
    source: DrawingSource;
    /** The image drawn on, or `null` while an attached file is being read. */
    base: Base | null;
    shapes: Shape[];
    tool: Tool;
    colour: Colour;
}

/** A drawing begun on `base`, or on a file still to read, with the first tool and colour. */
export function opened(source: DrawingSource, base: Base | null, shapes: Shape[] = []): Drawing {
    return { source, base, shapes, tool: "arrow", colour: "clay" };
}

/** Draw on it for a pasted image: a drawn one opens again on its base, its shapes still there. */
export function pastedDrawing(image: PastedImage): Drawing {
    const base = image.drawn?.base ?? { format: image.format, data: image.data };
    return opened({ pasted: image.key }, base, image.drawn?.shapes ?? []);
}

/** Whether two drawings draw on the same thing. */
export function sameSource(one: DrawingSource, other: DrawingSource): boolean {
    if ("pasted" in one || "pasted" in other) {
        return "pasted" in one && "pasted" in other && one.pasted === other.pasted;
    }
    return one.file === other.file && one.kept === other.kept;
}

/** The image a `data:` address holds, in a format agents read; `null` for anything else. */
export function baseOf(address: string): Base | null {
    const found = /^data:image\/(png|jpeg|gif|webp);base64,([A-Za-z0-9+/=]+)$/.exec(address);
    if (!found) {
        return null;
    }
    const [, format, data] = found;
    return format && data ? { format: format as ImageFormat, data } : null;
}

const IMAGE_NAME = /\.(png|jpe?g|gif|webp)$/i;

/**
 * Whether an attached file offers Draw on it: an image pasted into the session before, kept in
 * its `folder`, or an image in the task's `worktree` by its wording. The core checks again as
 * it reads one, links followed; a file anywhere else is never read for drawing.
 */
export function drawableFile(file: string, worktree: string | null, folder: string | null) {
    if (isPastedImage(file, folder)) {
        return true;
    }
    const root = worktree?.replace(/\/+$/, "") ?? "";
    if (root === "" || !IMAGE_NAME.test(file) || !file.startsWith(`${root}/`)) {
        return false;
    }
    const parts = file.slice(root.length + 1).split("/");
    return parts.every((part) => part !== "" && part !== "." && part !== "..");
}

/** A shape begun where the pointer went down, with the tool and colour chosen. */
export function begun(tool: Exclude<Tool, "text">, colour: Colour, at: Point): Shape {
    if (tool === "pen") {
        return { tool, colour, points: [at] };
    }
    if (tool === "blackout") {
        return { tool, from: at, to: at };
    }
    return { tool, colour, from: at, to: at };
}

/** `shape` drawn on to where the pointer has moved. */
export function extended(shape: Shape, at: Point): Shape {
    if (shape.tool === "text") {
        return shape;
    }
    if (shape.tool === "pen") {
        const last = shape.points.at(-1);
        const same = last !== undefined && last.x === at.x && last.y === at.y;
        return same ? shape : { ...shape, points: [...shape.points, at] };
    }
    return { ...shape, to: at };
}

/** Less than this, in the image's pixels, is no size: a click that did not mean to draw. */
const LEAST = 2;

/** How far apart two points are. */
function apart(one: Point, other: Point): number {
    return Math.hypot(other.x - one.x, other.y - one.y);
}

/** Whether `shape` has any size: an arrow some length, a box some width and height. */
function hasSize(shape: Shape): boolean {
    switch (shape.tool) {
        case "arrow":
            return apart(shape.from, shape.to) >= LEAST;
        case "box":
        case "blackout":
            return (
                Math.abs(shape.to.x - shape.from.x) >= LEAST &&
                Math.abs(shape.to.y - shape.from.y) >= LEAST
            );
        case "pen":
            return shape.points.some((point) => apart(shape.points[0] ?? point, point) >= LEAST);
        case "text":
            return shape.text.trim() !== "";
    }
}

/** `shape` once the pointer is let go of, or the text is done: `null` if it has no size. */
export function finished(shape: Shape): Shape | null {
    if (shape.tool === "text") {
        const text = shape.text.trim();
        return text === "" ? null : { ...shape, text };
    }
    return hasSize(shape) ? shape : null;
}

/** `shapes` with `shape` added, if it is one with a size. */
export function withShape(shapes: Shape[], shape: Shape | null): Shape[] {
    return shape === null ? shapes : [...shapes, shape];
}

/** `shapes` with the one drawn last taken back, as Undo does. */
export function undone(shapes: Shape[]): Shape[] {
    return shapes.slice(0, -1);
}

/**
 * Where in the image's pixels a pointer is, given where it is in the room the image is shown
 * in, from its top left corner, and how large that room and the image are. A pointer that went
 * beyond the edge is held at it.
 */
export function imagePoint(pointer: Point, shown: Size, image: Size): Point {
    const along = (at: number, room: number, length: number) =>
        room <= 0 ? 0 : Math.min(Math.max((at * length) / room, 0), length);
    return {
        x: along(pointer.x, shown.width, image.width),
        y: along(pointer.y, shown.height, image.height),
    };
}

/** How wide a line is drawn on an image this large: thicker on a larger one, as it is seen. */
export function strokeWidth(image: Size): number {
    return Math.max(2, Math.round(Math.max(image.width, image.height) / 300));
}

/** How tall text is drawn on an image this large. */
export function textSize(image: Size): number {
    return Math.max(14, Math.round(Math.max(image.width, image.height) / 40));
}

/** The two ends of an arrow's head at `to`, each `length` back from it, 30° off the shaft. */
export function arrowHead(from: Point, to: Point, length: number): [Point, Point] {
    const angle = Math.atan2(to.y - from.y, to.x - from.x);
    const end = (turn: number): Point => ({
        x: to.x - length * Math.cos(angle + turn),
        y: to.y - length * Math.sin(angle + turn),
    });
    return [end(-Math.PI / 6), end(Math.PI / 6)];
}

/**
 * The draft's images once a drawing is attached as `image`, the drawn version in the format it
 * was made in (`encodedDrawing`). A pasted image is replaced where it stands, keeping its base
 * and shapes to open again; with no shapes left it is its plain base again. For an attached
 * file, the drawn version goes beside it as a new pasted image, and the file stays; with
 * nothing drawn, nothing is added.
 */
export function attachedDrawing(
    images: PastedImage[],
    drawing: Drawing,
    image: Base,
): PastedImage[] {
    const { source, base, shapes } = drawing;
    if (base === null) {
        return images;
    }
    const drawn: Omit<PastedImage, "key"> = { ...image, drawn: { base, shapes } };
    if ("file" in source) {
        return shapes.length === 0 ? images : withImages(images, [drawn]);
    }
    const now = shapes.length === 0 ? { ...base } : drawn;
    if (!images.some((image) => image.key === source.pasted)) {
        return withImages(images, [now]);
    }
    return images.map((image) =>
        image.key === source.pasted ? { key: image.key, ...now } : image,
    );
}

/** The values each colour is painted in, and the face text is written in. */
export interface Paints {
    colours: Record<Colour, string>;
    font: string;
}

/** The points an arrow is drawn through: its shaft, then its head. */
function arrowLine(from: Point, to: Point, stroke: number): Point[] {
    const [left, right] = arrowHead(from, to, stroke * 4);
    return [from, to, left, to, right];
}

/**
 * How far below the top of a line of text `height` tall its baseline is, as a field one line
 * tall shows it while it is typed (`.draw-text`): centred on its height by the face's own
 * ascent and descent. Drawn there, the text does not move once it is kept.
 */
export function typedBaseline(
    height: number,
    face: Pick<TextMetrics, "fontBoundingBoxAscent" | "fontBoundingBoxDescent">,
): number {
    return (height + face.fontBoundingBoxAscent - face.fontBoundingBoxDescent) / 2;
}

/** Draws one shape, in the image's pixels. */
function paintShape(context: CanvasRenderingContext2D, shape: Shape, paints: Paints, size: Size) {
    const stroke = strokeWidth(size);
    if (shape.tool === "blackout") {
        context.fillStyle = BLACKOUT;
        const { from, to } = shape;
        context.fillRect(from.x, from.y, to.x - from.x, to.y - from.y);
        return;
    }
    const colour = paints.colours[shape.colour];
    context.strokeStyle = colour;
    context.fillStyle = colour;
    context.beginPath();
    if (shape.tool === "text") {
        const height = textSize(size);
        context.font = `600 ${height}px ${paints.font}`;
        const line = context.measureText(shape.text);
        context.fillText(shape.text, shape.at.x, shape.at.y + typedBaseline(height, line));
        return;
    }
    if (shape.tool === "box") {
        const { from, to } = shape;
        context.strokeRect(from.x, from.y, to.x - from.x, to.y - from.y);
        return;
    }
    const line = shape.tool === "pen" ? shape.points : arrowLine(shape.from, shape.to, stroke);
    for (const [at, point] of line.entries()) {
        if (at === 0) {
            context.moveTo(point.x, point.y);
        } else {
            context.lineTo(point.x, point.y);
        }
    }
    context.stroke();
}

/**
 * Paints `image` and the `shapes` drawn on it over the whole of `context`'s canvas, which is
 * the image's own size. On screen the image lies under the canvas and is `null` here, so that
 * a shape being drawn paints only the shapes, never the whole image again at every move; it is
 * painted with them once, at full size, to attach.
 */
export function paint(
    context: CanvasRenderingContext2D,
    image: CanvasImageSource | null,
    shapes: readonly Shape[],
    paints: Paints,
) {
    const size = { width: context.canvas.width, height: context.canvas.height };
    context.clearRect(0, 0, size.width, size.height);
    if (image !== null) {
        context.drawImage(image, 0, 0, size.width, size.height);
    }
    context.lineWidth = strokeWidth(size);
    context.lineCap = "round";
    context.lineJoin = "round";
    context.textBaseline = "alphabetic";
    for (const shape of shapes) {
        paintShape(context, shape, paints, size);
    }
}

/** Makes the painted drawing into an image file's bytes, as a canvas's `toBlob` does. */
export type Encode = (type: "image/png" | "image/jpeg", quality?: number) => Promise<Uint8Array>;

/** How well a drawing too large as a PNG is kept as a JPEG. */
export const JPEG_QUALITY = 0.92;

/**
 * The drawn version to attach, in the format its bytes are in (`checkImage`): a PNG, which keeps
 * every line sharp, or a JPEG where the PNG is too large to attach, as a large photo's is once
 * drawn on. One too large even as a JPEG is refused, saying so.
 */
export async function encodedDrawing(encode: Encode): Promise<Base> {
    for (const [type, quality] of [
        ["image/png", undefined],
        ["image/jpeg", JPEG_QUALITY],
    ] as const) {
        const bytes = await encode(type, quality);
        const checked = checkImage(bytes);
        if ("format" in checked) {
            return { format: checked.format, data: toBase64(bytes) };
        }
    }
    throw new Error(
        `This image is too large once drawn on: even as a JPEG it is more than ${MAX_IMAGE_MB} MB, the most an image can be to attach`,
    );
}

/**
 * The quiet line under the image in Draw on it, for an attached file: what is drawn goes beside it,
 * so black out hides nothing of the original from the agent. Nothing for a pasted image, which
 * the drawn version takes the place of.
 */
export function originalNote(source: DrawingSource): string | undefined {
    if ("pasted" in source) {
        return undefined;
    }
    return source.kept
        ? "The original stays attached, and the agent already has it from an earlier message"
        : "The original stays attached, and the agent can read it in the worktree";
}

/** Where the image of an attached file to draw on is read from, for the session it is in. */
export interface Reading {
    session: number;
    file: string;
    /** An image pasted into the session before, from its folder; else one of its worktree. */
    kept: boolean;
}

/** What to read to draw on `source` in session `sessionId`; `null` where nothing is read. */
export function readingFor(source: DrawingSource, sessionId: number | undefined): Reading | null {
    if (!("file" in source) || sessionId === undefined) {
        return null;
    }
    return { session: sessionId, file: source.file, kept: source.kept };
}

/**
 * The worktree of the task session `sessionId` is in, whose images it may draw on
 * (`drawableFile`); `null` for none, as in New task's box.
 */
export function drawingWorktree(projects: Project[], sessionId: number | undefined) {
    const session = sessionId === undefined ? undefined : findSession(projects, sessionId);
    return (session && findSessionHome(projects, session)?.task.worktree_path) ?? null;
}
