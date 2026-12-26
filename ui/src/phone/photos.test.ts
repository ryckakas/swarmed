import { describe, expect, it } from "vitest";
import { attachedDrawing, opened } from "../drawing";
import { type PastedImage, toBase64 } from "../images";
import { type Draft, NO_DRAFT } from "../sending";
import {
    hasRoom,
    inCall,
    LAST_STEP,
    noRoomSaid,
    photosSaid,
    STEPS,
    sessionGoneSaid,
    sizeAt,
    stepAt,
    takenOff,
    toMake,
    USUAL_MAX_BODY,
    unopenedSaid,
    withDrawn,
} from "./photos";

const MB = 1_000_000;

/** As much base64 as `bytes` bytes make. */
const base64 = (bytes: number) => "A".repeat(4 * Math.ceil(bytes / 3));

/** Photo `id`, 4 by 3, as made at the step at place `step`, `bytes` large. */
function photo(id: number, step: number, bytes = stepAt(step).bytes): PastedImage {
    const size = sizeAt({ width: 8000, height: 6000 }, stepAt(step));
    return { key: id, format: "jpeg", data: base64(bytes), photo: { id, step, size } };
}

const pasted = (key: number, bytes: number): PastedImage => ({
    key,
    format: "png",
    data: base64(bytes),
});

/** A draft with `images`, for which the photos `making` are being made. */
const draft = (images: PastedImage[], ...making: number[]): Draft => ({
    ...NO_DRAFT,
    images,
    making: making.map((id) => ({ id })),
});

const ids = (count: number) => Array.from({ length: count }, (_, at) => at + 1);

/** The step `count` photos picked at once are made at, beside `images`. */
const stepOf = (count: number, images: PastedImage[] = [], most = USUAL_MAX_BODY) =>
    toMake(draft(images, ...ids(count)), most).step;

describe("how large a photo is drawn", () => {
    const at = (width: number, height: number, step: number) =>
        sizeAt({ width, height }, stepAt(step));

    it("keeps to the pixels of its step, and to its shape", () => {
        for (const step of STEPS) {
            const { width, height } = sizeAt({ width: 8160, height: 6120 }, step);
            expect(width * height).toBeLessThanOrEqual(step.pixels * 1.001);
            expect(width * height).toBeGreaterThan(step.pixels * 0.99);
            expect(width / height).toBeCloseTo(4 / 3, 2);
        }
    });

    it("never enlarges one, however small", () => {
        expect(at(640, 480, 0)).toEqual({ width: 640, height: 480 });
        expect(at(300, 200, LAST_STEP)).toEqual({ width: 300, height: 200 });
        expect(at(1, 1, LAST_STEP)).toEqual({ width: 1, height: 1 });
    });

    it("keeps a long screenshot as wide as its words need", () => {
        // By its pixels alone it would be 346 wide.
        expect(at(1080, 10_800, LAST_STEP)).toEqual({ width: 720, height: 7200 });
        expect(at(10_800, 1080, LAST_STEP)).toEqual({ width: 7200, height: 720 });
        // One that is narrower to begin with stays as wide as it is.
        expect(at(600, 6000, LAST_STEP)).toEqual({ width: 600, height: 6000 });
    });

    it("makes no side longer than 8000 pixels, even where the other gets too short", () => {
        expect(at(1080, 24_000, LAST_STEP)).toEqual({ width: 360, height: 8000 });
        expect(at(100, 20_000, 0)).toEqual({ width: 40, height: 8000 });
        expect(at(1, 40_000, 0)).toEqual({ width: 1, height: 8000 });
    });
});

describe("the step the photos of a message share", () => {
    it("is the first at which all fit, as they usually come out", () => {
        expect([1, 4, 5, 7, 8, 12, 13, 22].map((count) => stepOf(count))).toEqual([
            0, 0, 1, 1, 2, 2, 3, 3,
        ]);
        // And the last for more, of which those that do not fit are left out.
        expect(stepOf(60)).toBe(LAST_STEP);
    });

    it("counts each as the base64 it goes in, in quotes and with a comma", () => {
        for (const bytes of [0, 1, 2, 3, 4, 1000]) {
            const image = toBase64(new Uint8Array(bytes));
            expect(inCall(bytes)).toBe(JSON.stringify(image).length + 1);
        }
    });

    it("leaves room for what was pasted, which is never made smaller", () => {
        const large = pasted(9, 3 * MB);
        expect(stepOf(2)).toBe(0);
        expect(stepOf(2, [large])).toBe(0);
        expect(stepOf(3, [large])).toBe(1);
        expect(toMake(draft([large], 1, 2, 3), USUAL_MAX_BODY).again).toEqual([]);
    });

    it("goes by what the Mac takes at once", () => {
        expect(stepOf(4, [], 4 * 1024 * 1024)).toBe(2);
        expect(stepOf(12, [], 32 * 1024 * 1024)).toBe(0);
    });

    it("has those that are there made smaller again as more come", () => {
        const four = ids(4).map((id) => photo(id, 0));
        const { step, again, fresh } = toMake(draft(four, 5, 6, 7), USUAL_MAX_BODY);
        expect(step).toBe(1);
        expect(again).toEqual(four);
        expect(fresh).toEqual([{ id: 5 }, { id: 6 }, { id: 7 }]);
    });

    it("is corrected by how large they really came out", () => {
        // Leaves of a tree, a third larger than most photos.
        expect(toMake(draft([photo(1, 0, 2 * MB)], 2, 3), USUAL_MAX_BODY).step).toBe(0);
        expect(toMake(draft([photo(1, 0, 2 * MB)], 2, 3, 4), USUAL_MAX_BODY).step).toBe(1);
        // At the next step they are larger than most as well.
        const large = ids(6).map((id) => photo(id, 0, 2 * MB));
        expect(toMake(draft(large), USUAL_MAX_BODY).step).toBe(2);
    });

    it("never goes up again, as others are taken off", () => {
        const two = [photo(1, 2), photo(2, 2)];
        expect(toMake(draft(two), USUAL_MAX_BODY)).toEqual({ step: 2, again: [], fresh: [] });
        expect(toMake(draft(two, 3), USUAL_MAX_BODY).step).toBe(2);
    });

    it("has a photo already there made smaller for an image pasted beside it", () => {
        const one = photo(1, 0);
        expect(toMake(draft([one, pasted(2, 5.5 * MB)]), USUAL_MAX_BODY)).toMatchObject({
            step: 2,
            again: [one],
        });
    });

    it("asks for nothing more once all are at the last step, whether they fit or not", () => {
        const over = [photo(1, LAST_STEP), pasted(2, 7 * MB)];
        expect(toMake(draft(over), USUAL_MAX_BODY).again).toEqual([]);
    });

    it("stops at the last step: what does not fit in there is not added", () => {
        const drawn = (bytes: number) => ({ data: base64(bytes), size: { width: 1, height: 1 } });
        const there = draft(ids(20).map((id) => photo(id, LAST_STEP)));
        // 5.6 MB are there, of 6.24.
        expect(hasRoom(there, drawn(0.6 * MB), LAST_STEP, USUAL_MAX_BODY)).toBe(true);
        expect(hasRoom(there, drawn(0.7 * MB), LAST_STEP, USUAL_MAX_BODY)).toBe(false);
        // Before that, all of them are only made smaller.
        expect(hasRoom(there, drawn(0.7 * MB), 0, USUAL_MAX_BODY)).toBe(true);
    });
});

describe("a photo that was drawn", () => {
    const size = { width: 20, height: 10 };
    const drawn = { data: "NEW", size };

    it("takes the place it was kept, behind what is there", () => {
        const before = draft([pasted(4, 3)], 7, 8);
        expect(withDrawn(before, 7, drawn, 1)).toEqual({
            images: [
                pasted(4, 3),
                { key: 5, format: "jpeg", data: "NEW", photo: { id: 7, step: 1, size } },
            ],
            making: [{ id: 8 }],
        });
        expect(withDrawn(draft([], 7), 7, drawn, 1).making).toBeUndefined();
    });

    it("takes its own place where it was made smaller again, under the same key", () => {
        const [one, two] = [photo(1, 0), photo(2, 0)];
        const { images } = withDrawn(draft([one, two], 1, 2), 1, drawn, 3);
        expect(images).toEqual([
            { key: 1, format: "jpeg", data: "NEW", photo: { id: 1, step: 3, size } },
            two,
        ]);
    });

    it("stays as it was where that failed, or made it no smaller, and is not tried again", () => {
        const one = photo(1, 0, 30);
        for (const none of [null, { data: base64(60), size }]) {
            const change = withDrawn(draft([one], 1), 1, none, 2);
            expect(change.images).toEqual([{ ...one, photo: { ...one.photo, step: 2 } }]);
            expect(change.making).toBeUndefined();
        }
    });

    it("is left out where a new one could not be opened", () => {
        expect(withDrawn(draft([], 1, 2), 1, null, 0)).toEqual({ making: [{ id: 2 }] });
    });

    it("is an image like any other once it was drawn on by hand, and keeps what was drawn", () => {
        const base = { format: "jpeg" as const, data: photo(1, 0).data };
        const shapes = [{ tool: "blackout" as const, from: { x: 0, y: 0 }, to: { x: 9, y: 9 } }];
        const drawing = { ...opened({ pasted: 1 }, base), shapes };
        const by = { format: "png" as const, data: base64(4 * MB) };
        const images = attachedDrawing([photo(1, 0), photo(2, 0)], drawing, by);
        const { step, again } = toMake(draft(images, 3, 4), USUAL_MAX_BODY);
        expect(step).toBe(2);
        expect(again.map(({ key }) => key)).toEqual([2]);
        expect(images[0]).toEqual({ key: 1, ...by, drawn: { base, shapes } });
    });
});

describe("taking a picture off", () => {
    it("takes one that is there, and with it that it is being made smaller again", () => {
        const [one, two] = [photo(1, 0), photo(2, 0)];
        expect(takenOff(draft([one, two], 1, 2, 3), one)).toEqual({
            images: [two],
            making: [{ id: 2 }, { id: 3 }],
        });
    });

    it("takes one that is not there yet", () => {
        expect(takenOff(draft([photo(1, 0)], 2, 3), { id: 2 })).toEqual({ making: [{ id: 3 }] });
    });

    it("leaves the photos alone where it was a pasted one", () => {
        expect(takenOff(draft([pasted(1, 3), photo(2, 0)], 3), pasted(1, 3))).toEqual({
            images: [photo(2, 0)],
        });
    });
});

describe("what is said of photos", () => {
    it("is how many are being made, then what they take of a message", () => {
        const said = (one: Draft) => photosSaid(one, USUAL_MAX_BODY);
        expect(said(draft([], 1))).toBe("Making 1 photo smaller…");
        expect(said(draft([photo(1, 0)], 1, 2, 3))).toBe("Making 3 photos smaller…");
        const three = [1, 2, 3].map((id) => photo(id, 0, 0.7 * MB));
        expect(said(draft(three))).toBe("3 photos, 2.1 of about 6 MB");
        expect(said(draft([...three, pasted(4, MB)]))).toBe("4 pictures, 3.1 of about 6 MB");
        expect(photosSaid(draft(three.slice(0, 1)), 512 * 1024)).toBe(
            "1 photo, 0.7 of about 0.3 MB",
        );
    });

    it("is nothing where there are none, as with images that were only pasted", () => {
        expect(photosSaid(NO_DRAFT, USUAL_MAX_BODY)).toBeNull();
        expect(photosSaid(draft([pasted(1, MB)]), USUAL_MAX_BODY)).toBeNull();
    });

    it("names the format of those that cannot be opened, where it is known", () => {
        expect(unopenedSaid(["HEIC"])).toBe(
            "1 photo was not added: this browser cannot open HEIC photos.",
        );
        expect(unopenedSaid(["HEIC", "TIFF", "HEIC"])).toBe(
            "3 photos were not added: this browser cannot open HEIC and TIFF photos.",
        );
        expect(unopenedSaid([null])).toBe("1 photo was not added: this browser cannot open it.");
        expect(unopenedSaid(["HEIC", null])).toBe(
            "2 photos were not added: this browser cannot open them.",
        );
    });

    it("says what to do with those that did not fit, and why one was not added", () => {
        expect(noRoomSaid(2)).toBe(
            "2 photos were not added: this message has no room for them. Made any smaller, they could not be read. Send it, then add them to the next one.",
        );
        expect(noRoomSaid(1)).toMatch(/^1 photo was not added: this message has no room for it\./);
        expect(sessionGoneSaid(1)).toBe("A photo was not added: its session is no longer there.");
        expect(sessionGoneSaid(3)).toBe(
            "3 photos were not added: their session is no longer there.",
        );
    });
});
