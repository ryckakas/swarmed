import { describe, expect, it } from "vitest";
import {
    arrowHead,
    attachedDrawing,
    BLACKOUT,
    baseOf,
    begun,
    COLOURS,
    drawableFile,
    extended,
    finished,
    imagePoint,
    opened,
    type Paints,
    paint,
    pastedDrawing,
    type Shape,
    sameSource,
    strokeWidth,
    TOOLS,
    textSize,
    undone,
    withShape,
} from "./drawing";
import type { PastedImage } from "./images";

const BASE = { format: "jpeg" as const, data: "/9j/AA==" };
const PNG = "iVBORw0KGgo=";

/** A shape dragged from `from` to `to` with `tool`, as the pointer draws one. */
function dragged(tool: "arrow" | "box" | "blackout" | "pen", from: number[], to: number[]) {
    const [x = 0, y = 0] = from;
    const [toX = 0, toY = 0] = to;
    return finished(extended(begun(tool, "moss", { x, y }), { x: toX, y: toY }));
}

describe("the tools and colours", () => {
    it("are five each, in the order the keys take them", () => {
        expect(TOOLS).toEqual(["arrow", "box", "blackout", "pen", "text"]);
        expect(COLOURS).toEqual(["clay", "pollen", "moss", "sky", "lilac"]);
    });
});

describe("drawing a shape", () => {
    it("begins, follows the pointer and finishes, each tool as it draws", () => {
        expect(dragged("arrow", [1, 2], [40, 50])).toEqual({
            tool: "arrow",
            colour: "moss",
            from: { x: 1, y: 2 },
            to: { x: 40, y: 50 },
        });
        expect(dragged("box", [10, 10], [5, 30])).toMatchObject({ tool: "box", to: { x: 5 } });
        // Black out has no colour: it is black in every palette.
        expect(dragged("blackout", [0, 0], [20, 20])).toEqual({
            tool: "blackout",
            from: { x: 0, y: 0 },
            to: { x: 20, y: 20 },
        });
    });

    it("keeps every point the pen passes, once each", () => {
        let pen = begun("pen", "sky", { x: 0, y: 0 });
        for (const at of [
            { x: 3, y: 0 },
            { x: 3, y: 0 },
            { x: 6, y: 4 },
        ]) {
            pen = extended(pen, at);
        }
        expect(pen.tool === "pen" && pen.points).toEqual([
            { x: 0, y: 0 },
            { x: 3, y: 0 },
            { x: 6, y: 4 },
        ]);
        expect(finished(pen)).toBe(pen);
    });

    it("drops a shape with no size: a click, a flat box, a dot, blank text", () => {
        expect(dragged("arrow", [5, 5], [5, 5])).toBeNull();
        expect(dragged("arrow", [5, 5], [6, 5])).toBeNull();
        expect(dragged("box", [5, 5], [40, 5])).toBeNull();
        expect(dragged("blackout", [5, 5], [5, 40])).toBeNull();
        expect(dragged("pen", [5, 5], [5, 5])).toBeNull();
        const blank: Shape = { tool: "text", colour: "clay", at: { x: 1, y: 1 }, text: "  " };
        expect(finished(blank)).toBeNull();
    });

    it("finishes text without the spaces around it", () => {
        const typed: Shape = { tool: "text", colour: "clay", at: { x: 1, y: 1 }, text: " here " };
        expect(finished(typed)).toEqual({ ...typed, text: "here" });
        // Text is not dragged.
        expect(extended(typed, { x: 9, y: 9 })).toBe(typed);
    });
});

describe("the shapes and Undo", () => {
    const arrow = dragged("arrow", [0, 0], [10, 10]);
    const box = dragged("box", [0, 0], [10, 10]);

    it("adds a shape with a size, and nothing for one without", () => {
        const shapes = withShape(withShape([], arrow), box);
        expect(shapes).toEqual([arrow, box]);
        expect(withShape(shapes, null)).toBe(shapes);
    });

    it("takes back the shape drawn last, one at a time, and nothing once none is left", () => {
        const shapes = withShape(withShape([], arrow), box);
        expect(undone(shapes)).toEqual([arrow]);
        expect(undone(undone(shapes))).toEqual([]);
        expect(undone([])).toEqual([]);
    });
});

describe("imagePoint", () => {
    it("scales a pointer in the room the image is shown in to the image's own pixels", () => {
        const shown = { width: 400, height: 300 };
        const image = { width: 1600, height: 1200 };
        expect(imagePoint({ x: 100, y: 150 }, shown, image)).toEqual({ x: 400, y: 600 });
    });

    it("holds a pointer that went beyond the edge at it", () => {
        const shown = { width: 400, height: 300 };
        const image = { width: 800, height: 600 };
        expect(imagePoint({ x: -20, y: 500 }, shown, image)).toEqual({ x: 0, y: 600 });
        expect(imagePoint({ x: 10, y: 10 }, { width: 0, height: 0 }, image)).toEqual({
            x: 0,
            y: 0,
        });
    });
});

describe("sizes", () => {
    it("draws thicker lines and larger text on a larger image, never too thin to see", () => {
        expect(strokeWidth({ width: 64, height: 64 })).toBe(2);
        expect(strokeWidth({ width: 960, height: 600 })).toBe(3);
        expect(strokeWidth({ width: 2880, height: 1800 })).toBe(10);
        expect(textSize({ width: 64, height: 64 })).toBe(14);
        expect(textSize({ width: 960, height: 600 })).toBe(24);
        expect(textSize({ width: 1800, height: 2880 })).toBe(72);
    });
});

describe("arrowHead", () => {
    it("puts the head's two ends back from the tip, on either side of the shaft", () => {
        const [left, right] = arrowHead({ x: 0, y: 0 }, { x: 100, y: 0 }, 20);
        expect(left.x).toBeCloseTo(100 - 20 * Math.cos(Math.PI / 6));
        expect(right.x).toBeCloseTo(left.x);
        expect(left.y).toBeCloseTo(10);
        expect(right.y).toBeCloseTo(-10);
    });
});

describe("baseOf", () => {
    it("reads an image a format agents read out of a data address", () => {
        expect(baseOf(`data:image/png;base64,${PNG}`)).toEqual({ format: "png", data: PNG });
        expect(baseOf("data:image/jpeg;base64,/9j/AA==")).toEqual(BASE);
    });

    it("is nothing for anything else", () => {
        expect(baseOf("data:image/svg+xml;base64,PHN2Zz4=")).toBeNull();
        expect(baseOf("https://example.test/a.png")).toBeNull();
        expect(baseOf("data:image/png;base64,")).toBeNull();
    });
});

describe("drawableFile", () => {
    const worktree = "/Users/you/swarmed/storefront/fix-login";
    const folder = "/data/attachments/4";

    it("offers an image in the task's worktree", () => {
        expect(drawableFile(`${worktree}/public/logo.png`, worktree, folder)).toBe(true);
        expect(drawableFile(`${worktree}/shot.JPEG`, `${worktree}/`, folder)).toBe(true);
        expect(drawableFile(`${worktree}/a.webp`, worktree, null)).toBe(true);
    });

    it("offers an image pasted into the session before, kept in its folder", () => {
        expect(drawableFile(`${folder}/pasted-2.png`, worktree, folder)).toBe(true);
        expect(drawableFile(`${folder}/pasted-2.png`, null, folder)).toBe(true);
        // One a tool returned is the user's alone, never drawn on to go to an agent.
        expect(drawableFile(`${folder}/tool-x-1.png`, worktree, folder)).toBe(false);
    });

    it("offers nothing outside the worktree, nor a file that is no image agents read", () => {
        expect(drawableFile("/Users/you/Desktop/login-error.png", worktree, folder)).toBe(false);
        expect(drawableFile(`${worktree}-other/a.png`, worktree, folder)).toBe(false);
        expect(drawableFile(`${worktree}/../secret.png`, worktree, folder)).toBe(false);
        expect(drawableFile(`${worktree}/docs/./a.png`, worktree, folder)).toBe(false);
        expect(drawableFile(`${worktree}/docs/scan.tiff`, worktree, folder)).toBe(false);
        expect(drawableFile(`${worktree}/README.md`, worktree, folder)).toBe(false);
        // New task's box: no worktree and no folder, so only pasted images.
        expect(drawableFile(`${worktree}/public/logo.png`, null, null)).toBe(false);
        expect(drawableFile("/a.png", "", null)).toBe(false);
    });
});

describe("opening a drawing", () => {
    it("opens a plain paste on itself, with nothing drawn yet", () => {
        const image: PastedImage = { key: 3, ...BASE };
        expect(pastedDrawing(image)).toEqual({
            source: { pasted: 3 },
            base: BASE,
            shapes: [],
            tool: "arrow",
            colour: "clay",
        });
    });

    it("opens a drawn paste on its base again, its shapes still there to undo", () => {
        const shapes = [dragged("box", [0, 0], [9, 9])].filter((shape) => shape !== null);
        const image: PastedImage = {
            key: 3,
            format: "png",
            data: PNG,
            drawn: { base: BASE, shapes },
        };
        const drawing = pastedDrawing(image);
        expect(drawing.base).toEqual(BASE);
        expect(drawing.shapes).toBe(shapes);
    });

    it("tells drawings on the same thing apart from others", () => {
        expect(sameSource({ pasted: 1 }, { pasted: 1 })).toBe(true);
        expect(sameSource({ pasted: 1 }, { pasted: 2 })).toBe(false);
        expect(sameSource({ pasted: 1 }, { file: "/a.png", kept: false })).toBe(false);
        expect(sameSource({ file: "/a.png", kept: true }, { file: "/a.png", kept: true })).toBe(
            true,
        );
        expect(sameSource({ file: "/a.png", kept: true }, { file: "/b.png", kept: true })).toBe(
            false,
        );
    });
});

describe("attachedDrawing", () => {
    const box = [dragged("box", [0, 0], [9, 9])].filter((shape) => shape !== null);
    const first: PastedImage = { key: 1, format: "png", data: PNG };
    const second: PastedImage = { key: 2, ...BASE };

    it("replaces a paste where it stands, keeping its base and shapes to open again", () => {
        const drawing = { ...opened({ pasted: 2 }, BASE), shapes: box };
        expect(attachedDrawing([first, second], drawing, "DRAWN")).toEqual([
            first,
            { key: 2, format: "png", data: "DRAWN", drawn: { base: BASE, shapes: box } },
        ]);
    });

    it("gives a drawn paste its plain base back once every shape is undone", () => {
        const drawn: PastedImage = {
            key: 2,
            format: "png",
            data: "OLD",
            drawn: { base: BASE, shapes: box },
        };
        const drawing = { ...pastedDrawing(drawn), shapes: [] };
        expect(attachedDrawing([first, drawn], drawing, "DRAWN")).toEqual([
            first,
            { key: 2, ...BASE },
        ]);
    });

    it("puts the drawn version of a file beside it, the file staying where it is", () => {
        const drawing = { ...opened({ file: "/w/a.jpg", kept: false }, BASE), shapes: box };
        expect(attachedDrawing([first], drawing, "DRAWN")).toEqual([
            first,
            { key: 2, format: "png", data: "DRAWN", drawn: { base: BASE, shapes: box } },
        ]);
        // Nothing drawn on a file adds nothing.
        expect(attachedDrawing([first], { ...drawing, shapes: [] }, "DRAWN")).toEqual([first]);
    });

    it("adds a paste taken off meanwhile as a new one, and nothing for a file never read", () => {
        const drawing = { ...opened({ pasted: 7 }, BASE), shapes: box };
        expect(attachedDrawing([first], drawing, "DRAWN")).toHaveLength(2);
        const unread = opened({ file: "/w/a.jpg", kept: false }, null);
        expect(attachedDrawing([first], unread, "DRAWN")).toEqual([first]);
    });
});

describe("paint", () => {
    /** A canvas context that notes what is drawn, as far as these shapes draw. */
    function noting() {
        const calls: string[] = [];
        const note =
            (name: string) =>
            (...args: unknown[]) =>
                calls.push(`${name} ${args.filter((arg) => typeof arg !== "object").join(",")}`);
        const context = {
            canvas: { width: 960, height: 600 },
            clearRect: note("clear"),
            drawImage: note("image"),
            fillRect: note("fillRect"),
            strokeRect: note("strokeRect"),
            fillText: note("text"),
            beginPath: note("begin"),
            moveTo: note("move"),
            lineTo: note("line"),
            stroke: note("stroke"),
        } as unknown as CanvasRenderingContext2D;
        return { context, calls };
    }
    const paints: Paints = {
        colours: { clay: "#c1", pollen: "#c2", moss: "#c3", sky: "#c4", lilac: "#c5" },
        font: "sans-serif",
    };

    it("paints the image over the whole canvas, then each shape in its colour", () => {
        const { context, calls } = noting();
        const shapes: Shape[] = [
            { tool: "blackout", from: { x: 1, y: 2 }, to: { x: 11, y: 22 } },
            { tool: "text", colour: "sky", at: { x: 5, y: 6 }, text: "here" },
        ];
        paint(context, {} as CanvasImageSource, shapes, paints);
        expect(calls).toEqual([
            "clear 0,0,960,600",
            "image 0,0,960,600",
            "fillRect 1,2,10,20",
            "begin ",
            "text here,5,6",
        ]);
        // The text is in its colour; black out was black whatever the palette.
        expect(context.fillStyle).toBe("#c4");
        expect(BLACKOUT).toBe("#000");
        expect(context.lineWidth).toBe(strokeWidth({ width: 960, height: 600 }));
    });

    it("draws an arrow's shaft and head in one line", () => {
        const { context, calls } = noting();
        const arrow: Shape = {
            tool: "arrow",
            colour: "clay",
            from: { x: 0, y: 0 },
            to: { x: 90, y: 0 },
        };
        paint(context, {} as CanvasImageSource, [arrow], paints);
        expect(calls.filter((call) => call.startsWith("move"))).toHaveLength(1);
        expect(calls.filter((call) => call.startsWith("line"))).toHaveLength(4);
        expect(context.strokeStyle).toBe("#c1");
    });
});
