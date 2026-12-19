import { describe, expect, it } from "vitest";
import {
    fitted,
    MOST_ENLARGED,
    modeShown,
    modesFor,
    onionOpacity,
    opensInViewer,
    shownAs,
    sideThere,
    swipeClip,
    versionSaid,
} from "./versions";

describe("shownAs", () => {
    it("tells images, pages, Markdown and what the viewer shows by their extension, in any case", () => {
        for (const path of ["a.png", "b/c.JPG", "d.jpeg", "e.gif", "f.webp", "icons/check.SVG"]) {
            expect(shownAs(path)).toBe("image");
        }
        expect(shownAs("public/index.html")).toBe("html");
        expect(shownAs("old.HTM")).toBe("html");
        expect(shownAs("README.md")).toBe("markdown");
        expect(shownAs("docs/guide.markdown")).toBe("markdown");
        expect(shownAs("report.Pdf")).toBe("viewer");
    });

    it("leaves a PDF and an image the window does not draw to the system's viewer", () => {
        const paths = ["report.pdf", "scan.tif", "docs/scan.TIFF", "photo.heic", "photo.HEIF"];
        for (const path of [...paths, "icon.bmp", "banner.avif"]) {
            expect(shownAs(path)).toBe("viewer");
        }
    });

    it("leaves anything else to its diff", () => {
        expect(shownAs("src/main.ts")).toBe("diff");
        expect(shownAs("Makefile")).toBe("diff");
        expect(shownAs("archive.png.gz")).toBe("diff");
        // A folder's dot is not the file's.
        expect(shownAs("public.png/notes")).toBe("diff");
        // A name that is only an extension has none.
        expect(shownAs("docs/.md")).toBe("diff");
        expect(shownAs("odd.constructor")).toBe("diff");
    });
});

describe("modesFor", () => {
    it("compares a changed image three ways, side by side first, with its diff last", () => {
        expect(modesFor("image", "modified")).toEqual(["side", "swipe", "onion", "diff"]);
    });

    it("shows an added or deleted image alone, with its diff", () => {
        expect(modesFor("image", "added")).toEqual(["image", "diff"]);
        expect(modesFor("image", "deleted")).toEqual(["image", "diff"]);
    });

    it("previews a page or Markdown still there, after its diff", () => {
        expect(modesFor("html", "modified")).toEqual(["diff", "preview"]);
        expect(modesFor("markdown", "added")).toEqual(["diff", "preview"]);
        expect(modesFor("html", "deleted")).toEqual([]);
        expect(modesFor("markdown", "deleted")).toEqual([]);
    });

    it("offers nothing to choose for what the viewer shows or any other file", () => {
        expect(modesFor("viewer", "modified")).toEqual([]);
        expect(modesFor("viewer", "added")).toEqual([]);
        expect(modesFor("viewer", "deleted")).toEqual([]);
        expect(modesFor("diff", "added")).toEqual([]);
    });
});

describe("modeShown", () => {
    it("is the one chosen while it is offered, else the first, else the diff", () => {
        const image = modesFor("image", "modified");
        expect(modeShown(image, null)).toBe("side");
        expect(modeShown(image, "onion")).toBe("onion");
        // The same file read from a turn that added it.
        expect(modeShown(modesFor("image", "added"), "onion")).toBe("image");
        expect(modeShown([], "preview")).toBe("diff");
    });
});

describe("sideThere", () => {
    it("is the old side of a deleted file and the new side of any other", () => {
        expect(sideThere("deleted")).toBe("old");
        expect(sideThere("added")).toBe("new");
        expect(sideThere("modified")).toBe("new");
    });
});

describe("the swipe and the onion skin", () => {
    it("clips the new image from its left up to the divider", () => {
        expect(swipeClip(0)).toBe("inset(0 0 0 0%)");
        expect(swipeClip(37.5)).toBe("inset(0 0 0 37.5%)");
        expect(swipeClip(100)).toBe("inset(0 0 0 100%)");
    });

    it("draws the new image as opaque as the slider is far along", () => {
        expect(onionOpacity(0)).toBe(0);
        expect(onionOpacity(25)).toBe(0.25);
        expect(onionOpacity(100)).toBe(1);
    });

    it("keeps a value out of range at the nearest end, and a missing one in the middle", () => {
        expect(swipeClip(-10)).toBe("inset(0 0 0 0%)");
        expect(swipeClip(140)).toBe("inset(0 0 0 100%)");
        expect(onionOpacity(250)).toBe(1);
        expect(onionOpacity(Number.NaN)).toBe(0.5);
    });
});

describe("fitted", () => {
    const room = { width: 600, height: 300 };

    it("scales both by one scale, so that the larger fits and the smaller stays smaller", () => {
        const fit = fitted({ width: 1200, height: 400 }, { width: 800, height: 900 }, room);
        // The widest is 1200 and the tallest 900: the tallest decides.
        expect(fit?.scale).toBeCloseTo(300 / 900);
        expect(fit?.width).toBeCloseTo(400);
        expect(fit?.height).toBeCloseTo(300);
        expect(fit?.enlarged).toBe(false);
    });

    it("enlarges small images, but at most so far, pixelated", () => {
        const fit = fitted({ width: 16, height: 16 }, { width: 24, height: 16 }, room);
        expect(fit).toEqual({
            scale: MOST_ENLARGED,
            width: 24 * MOST_ENLARGED,
            height: 16 * MOST_ENLARGED,
            enlarged: true,
        });
    });

    it("draws images that fit as they are", () => {
        expect(fitted({ width: 600, height: 150 }, null, room)).toEqual({
            scale: 1,
            width: 600,
            height: 150,
            enlarged: false,
        });
    });

    it("leaves out a side with no size, and has nothing to fit when neither has one", () => {
        expect(fitted(null, { width: 300, height: 300 }, room)?.scale).toBe(1);
        expect(fitted({ width: 0, height: 0 }, { width: 150, height: 75 }, room)?.width).toBe(
            150 * 4,
        );
        expect(fitted(null, { width: 0, height: 0 }, room)).toBeNull();
    });

    it("never scales below nothing in a room not measured yet", () => {
        expect(fitted({ width: 10, height: 10 }, null, { width: 0, height: 0 })?.scale).toBe(0);
    });
});

describe("versionSaid", () => {
    it("says an image's pixels and bytes, and its bytes alone until its pixels are known", () => {
        const image = { kind: "image", address: "data:image/png;base64,", bytes: 2048 } as const;
        expect(versionSaid(image, { width: 64, height: 48 })).toBe("64 × 48 px, 2.0 kB");
        expect(versionSaid(image, null)).toBe("2.0 kB");
    });

    it("says what anything else is", () => {
        const tiff = { kind: "other", what: "a TIFF image", bytes: 512, opens: true } as const;
        expect(versionSaid(tiff, null)).toBe("a TIFF image, 512 B");
        const svg = {
            kind: "text",
            text: "<svg",
            truncated: false,
            bytes: 4,
            opens: false,
        } as const;
        expect(versionSaid(svg, null)).toBe("text, 4 B");
        expect(versionSaid({ kind: "absent" }, null)).toBe("none");
    });
});

describe("opensInViewer", () => {
    it("offers what the core says it opens", () => {
        const tiff = { kind: "other", what: "a TIFF image", bytes: 512, opens: true } as const;
        expect(opensInViewer(tiff)).toBe(true);
        const large = {
            kind: "other",
            what: "a file over 10 MB",
            bytes: 11e6,
            opens: true,
        } as const;
        expect(opensInViewer(large)).toBe(true);
        const broken = {
            kind: "text",
            text: "not a PNG",
            truncated: false,
            bytes: 9,
            opens: true,
        } as const;
        expect(opensInViewer(broken)).toBe(true);
    });

    it("offers nothing the core refuses: a link, an SVG read as text, a page", () => {
        const link = { kind: "other", what: "a link", bytes: 8, opens: false } as const;
        expect(opensInViewer(link)).toBe(false);
        const svg = {
            kind: "text",
            text: "<svg",
            truncated: false,
            bytes: 4,
            opens: false,
        } as const;
        expect(opensInViewer(svg)).toBe(false);
    });

    it("offers no image, which is drawn, and nothing absent", () => {
        const image = { kind: "image", address: "data:image/png;base64,", bytes: 2048 } as const;
        expect(opensInViewer(image)).toBe(false);
        expect(opensInViewer({ kind: "absent" })).toBe(false);
    });
});
