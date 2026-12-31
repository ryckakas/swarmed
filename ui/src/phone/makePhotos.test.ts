import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import type { RemoteLink } from "../api/client";
import { sampleProjects } from "../api/mock";
import { CHATS } from "../chats";
import type { PastedImage } from "../images";
import { type NewPlace, wordsAt } from "../phoneNew";
import { type Draft, isMaking, NO_DRAFT } from "../sending";
import { useStore } from "../store";
import { findSession } from "../tree";
import { choosePhotos } from "./AddPhotos";
import { type DraftPlace, newPlace, PhotoMaker, sessionPlace } from "./makePhotos";
import { LAST_STEP, STEPS, type Step, sizeAt, USUAL_MAX_BODY } from "./photos";
import type { Made, MakeSmaller } from "./pixels";

const MB = 1_000_000;
const [ONE, OTHER] = [2, 3];

const base64 = (bytes: number) => "A".repeat(4 * Math.ceil(bytes / 3));

/** A photo as a phone hands it over, told from others by its name. */
const file = (name: string) => new File([name], `${name}.jpg`, { type: "image/jpeg" });
const files = (count: number) => Array.from({ length: count }, (_, at) => file(`${at + 1}`));

/** Stands in for a browser that draws: each photo is done once `finish` says so. */
class Drawing {
    /** What is being drawn, the last asked for last. */
    readonly asked: { photo: Blob | string; step: number; signal: AbortSignal }[] = [];
    /** How many are drawn at the same time, at most. */
    most = 0;
    private readonly under: ((made: Made) => void)[] = [];

    /** `bytes` says how large one comes out, by its step. */
    constructor(private readonly bytes: (step: Step) => number = (step) => step.bytes) {}

    readonly make: MakeSmaller = (photo, step, signal) =>
        new Promise((done) => {
            this.asked.push({ photo, step: STEPS.indexOf(step), signal });
            const over = (made: Made) => {
                this.under.splice(this.under.indexOf(over), 1);
                done(made);
            };
            this.under.push(over);
            this.most = Math.max(this.most, this.under.length);
            signal.addEventListener("abort", () => over({ unopened: null }), { once: true });
        });

    /** Has the photo that is being drawn done, as `made` or as `bytes` says. */
    async finish(made?: Made) {
        const step = STEPS[this.asked.at(-1)?.step ?? 0] ?? STEPS[0];
        const size = sizeAt({ width: 4000, height: 3000 }, step);
        this.under[0]?.(made ?? { data: base64(this.bytes(step)), size });
        await settled();
    }

    /** Has all of them done, one after the other. */
    async finishAll() {
        while (this.under.length > 0) {
            await this.finish();
        }
    }
}

/** Lets what waits for a promise go on. */
const settled = () => new Promise((done) => setTimeout(done, 0));

const box = (id: number): Draft => useStore.getState().drafts[id] ?? NO_DRAFT;
const photos = (id: number) => box(id).images.map(({ photo }) => photo?.id);
const making = (id: number) => box(id).making?.map((one) => one.id) ?? [];
const steps = (id: number) => box(id).images.map(({ photo }) => photo?.step);
const edit = (id: number, change: Partial<Draft>) => useStore.getState().editDraft(id, change);

const said = vi.fn<(words: string) => void>();

function makerOf(drawing: Drawing, maxBody = USUAL_MAX_BODY) {
    return new PhotoMaker(drawing.make, () => maxBody, said);
}

beforeEach(() => {
    said.mockClear();
    useStore.setState({
        projects: sampleProjects(),
        drafts: {},
        newTaskDrafts: {},
        newSessionDrafts: {},
    });
});
afterEach(() => vi.unstubAllGlobals());

describe("photos added to a message", () => {
    it("have their places at once, and are made one at a time, in the order picked", async () => {
        const drawing = new Drawing();
        makerOf(drawing).add(sessionPlace(ONE), files(3));
        expect(making(ONE)).toEqual([1, 2, 3]);
        expect(photos(ONE)).toEqual([]);
        await drawing.finish();
        expect([photos(ONE), making(ONE)]).toEqual([[1], [2, 3]]);
        await drawing.finishAll();
        expect([photos(ONE), box(ONE).making]).toEqual([[1, 2, 3], undefined]);
        expect(drawing.asked.map(({ photo }) => (photo as File).name)).toEqual([
            "1.jpg",
            "2.jpg",
            "3.jpg",
        ]);
        expect(drawing.most).toBe(1);
        expect(said).not.toHaveBeenCalled();
    });

    it("go to the session they were picked for, whichever others are picked for meanwhile", async () => {
        const drawing = new Drawing();
        const maker = makerOf(drawing);
        maker.add(sessionPlace(ONE), files(2));
        maker.add(sessionPlace(OTHER), files(1));
        maker.add(sessionPlace(ONE), files(1));
        useStore.setState({ selectedSessionId: OTHER });
        await drawing.finishAll();
        expect(photos(ONE)).toEqual([1, 2, 4]);
        expect(photos(OTHER)).toEqual([3]);
        expect(drawing.most).toBe(1);
    });

    it("leave what is typed and pasted meanwhile as it is", async () => {
        const drawing = new Drawing();
        makerOf(drawing).add(sessionPlace(ONE), files(1));
        const image: PastedImage = { key: 1, format: "png", data: "AAAA" };
        edit(ONE, { text: "Look at this.", images: [image] });
        await drawing.finishAll();
        expect(box(ONE).text).toBe("Look at this.");
        expect(box(ONE).images.map(({ key }) => key)).toEqual([1, 2]);
        expect(box(ONE).images[0]).toBe(image);
    });

    it("are said not to be added where their session is gone as they come", () => {
        const drawing = new Drawing();
        useStore.setState({ projects: [] });
        makerOf(drawing).add(sessionPlace(ONE), files(1));
        expect(said).toHaveBeenCalledExactlyOnceWith(
            "A photo was not added: its session is no longer there.",
        );
        expect(useStore.getState().drafts).toEqual({});
        expect(drawing.asked).toEqual([]);
    });

    it("change nothing where none was picked", () => {
        makerOf(new Drawing()).add(sessionPlace(ONE), []);
        expect(useStore.getState().drafts).toEqual({});
    });
});

describe("a photo no longer wanted", () => {
    it("is given up at once as it is taken off, and the next one is made", async () => {
        const drawing = new Drawing();
        makerOf(drawing).add(sessionPlace(ONE), files(3));
        edit(ONE, { making: [{ id: 2 }, { id: 3 }] });
        expect(drawing.asked[0]?.signal.aborted).toBe(true);
        await settled();
        await drawing.finishAll();
        expect(photos(ONE)).toEqual([2, 3]);
        expect(said).not.toHaveBeenCalled();
    });

    it("is never made where it was taken off before its turn", async () => {
        const drawing = new Drawing();
        makerOf(drawing).add(sessionPlace(ONE), files(3));
        edit(ONE, { making: [{ id: 1 }, { id: 3 }] });
        await drawing.finishAll();
        expect(photos(ONE)).toEqual([1, 3]);
        expect(drawing.asked).toHaveLength(2);
    });

    it("brings back no draft that went with its session", async () => {
        const drawing = new Drawing();
        const maker = makerOf(drawing);
        maker.add(sessionPlace(ONE), files(2));
        maker.add(sessionPlace(OTHER), files(1));
        const { projects } = useStore.getState();
        useStore.setState({
            projects: projects.map((project) => ({
                ...project,
                tasks: project.tasks.map((task) => ({
                    ...task,
                    sessions: task.sessions.filter(({ id }) => id !== ONE),
                })),
            })),
            drafts: { [OTHER]: box(OTHER) },
        });
        expect(findSession(useStore.getState().projects, ONE)).toBeUndefined();
        await settled();
        await drawing.finishAll();
        expect(useStore.getState().drafts[ONE]).toBeUndefined();
        expect(photos(OTHER)).toEqual([3]);
    });
});

describe("photos too large for one message together", () => {
    it("have those that are there made smaller again, from what was made of them", async () => {
        const drawing = new Drawing();
        const maker = makerOf(drawing);
        maker.add(sessionPlace(ONE), files(4));
        await drawing.finishAll();
        expect(steps(ONE)).toEqual([0, 0, 0, 0]);
        const [first] = box(ONE).images;
        maker.add(sessionPlace(ONE), files(1));
        // Each moves again where it stands, and the message waits for all of them.
        expect([photos(ONE), making(ONE)]).toEqual([
            [1, 2, 3, 4],
            [1, 2, 3, 4, 5],
        ]);
        expect(drawing.asked[4]?.photo).toBe(`data:image/jpeg;base64,${first?.data}`);
        await drawing.finishAll();
        expect([photos(ONE), steps(ONE)]).toEqual([
            [1, 2, 3, 4, 5],
            [1, 1, 1, 1, 1],
        ]);
    });

    it("go down a step where they came out larger than most", async () => {
        const drawing = new Drawing((step) => step.bytes * 1.5);
        makerOf(drawing).add(sessionPlace(ONE), files(4));
        await drawing.finishAll();
        expect(steps(ONE)).toEqual([1, 1, 1, 1]);
        // The first was made at the better step before that was known.
        expect(drawing.asked.map(({ step }) => step)).toEqual([0, 1, 1, 1, 1]);
    });

    it("fit in the end, however many and however large, but for those said not to be added", async () => {
        for (const count of [1, 5, 12, 30, 60]) {
            for (const larger of [0.4, 1, 1.7, 4]) {
                useStore.setState({ drafts: {} });
                said.mockClear();
                const drawing = new Drawing((step) => step.bytes * larger);
                makerOf(drawing).add(sessionPlace(ONE), files(count));
                await drawing.finishAll();
                const { images } = box(ONE);
                const call = JSON.stringify({ id: ONE, images: images.map(({ data }) => data) });
                expect(call.length).toBeLessThan(USUAL_MAX_BODY);
                expect(new Set(steps(ONE)).size).toBe(1);
                const left = count - images.length;
                expect(photos(ONE)).toEqual(images.map((_, at) => at + 1));
                expect(said).toHaveBeenCalledTimes(left > 0 ? 1 : 0);
                if (left > 0) {
                    expect(steps(ONE)[0]).toBe(LAST_STEP);
                    expect(said.mock.lastCall?.[0]).toContain(`${left} photos were not added`);
                }
            }
        }
    });

    it("are looked at again as an image is pasted beside them, which stays as it is", async () => {
        const drawing = new Drawing();
        const maker = makerOf(drawing);
        const place = sessionPlace(ONE);
        maker.add(place, files(2));
        await drawing.finishAll();
        maker.refit(place);
        expect(drawing.asked).toHaveLength(2);
        const image: PastedImage = { key: 9, format: "png", data: base64(4.5 * MB) };
        edit(ONE, { images: [...box(ONE).images, image] });
        maker.refit(place);
        expect(making(ONE)).toEqual([1, 2]);
        await drawing.finishAll();
        expect(steps(ONE)).toEqual([1, 1, undefined]);
        expect(box(ONE).images[2]).toBe(image);
    });

    it("keep one as it is that was drawn on while it was to be made smaller", async () => {
        const drawing = new Drawing();
        const maker = makerOf(drawing);
        maker.add(sessionPlace(ONE), files(4));
        await drawing.finishAll();
        maker.add(sessionPlace(ONE), files(1));
        const byHand: PastedImage = { key: 1, format: "png", data: base64(MB) };
        edit(ONE, { images: box(ONE).images.with(0, byHand) });
        await settled();
        await drawing.finishAll();
        expect(box(ONE).images[0]).toBe(byHand);
        expect(photos(ONE)).toEqual([undefined, 2, 3, 4, 5]);
        expect(box(ONE).making).toBeUndefined();
    });
});

describe("photos added to what is started in New", () => {
    const shop = sampleProjects().find(({ chats, group, tasks }) => !(chats || group) && tasks[0]);
    const HOME = { home: shop?.name ?? "" };
    const IN_TASK = { ...HOME, task: shop?.tasks[0]?.id ?? 0 };
    const CHAT = { home: CHATS };
    const wordsOf = (place: NewPlace) => wordsAt(useStore.getState(), place);

    it("go to the place they were added for, each to its own", async () => {
        const drawing = new Drawing();
        const maker = makerOf(drawing);
        const places = [HOME, IN_TASK, CHAT];
        for (const place of places) {
            maker.add(newPlace(place), files(1));
        }
        expect(new Set(places.map((place) => newPlace(place).key)).size).toBe(3);
        expect(places.map((place) => isMaking(wordsOf(place)))).toEqual([true, true, true]);
        await drawing.finishAll();
        const made = places.map((place) => wordsOf(place).images.map(({ photo }) => photo?.id));
        expect(made).toEqual([[1], [2], [3]]);
        expect(places.map((place) => isMaking(wordsOf(place)))).toEqual([false, false, false]);
        expect(useStore.getState().drafts).toEqual({});
    });

    it("have no place where the repository or the task is gone, but always a chat's", () => {
        const there = () => [HOME, IN_TASK, CHAT].map((place) => newPlace(place).read() !== null);
        expect(there()).toEqual([true, true, true]);
        useStore.setState({ projects: [] });
        expect(there()).toEqual([false, false, true]);
    });
});

describe("photos that cannot be made small enough", () => {
    /** What the images of a message may take of the call, in characters. */
    const ROOM = USUAL_MAX_BODY - 64 * 1024;
    const taken = (id: number) =>
        box(id).images.reduce((sum, { data }) => sum + data.length + 3, 0);
    /** Photos that come out at so many megabytes at each step. */
    const at = (...sizes: number[]) =>
        new Drawing((step) => (sizes[STEPS.indexOf(step)] ?? 0) * MB);
    const noRoom = (count: number) =>
        expect.stringMatching(
            `^${count} photos? (was|were) not added: this message has no room for (it|them)[.]`,
        );

    /** Whether the message ever looked done, so that it could be sent, while it was too large. */
    let everOver = false;
    let unwatch: () => void = () => undefined;
    beforeEach(() => {
        everOver = false;
        unwatch = useStore.subscribe(() => {
            everOver ||= !isMaking(box(ONE)) && taken(ONE) > ROOM;
        });
    });
    afterEach(() => unwatch());

    it("lose the last of those picked at once, until the others fit", async () => {
        const drawing = at(2.2, 2.0, 1.9, 1.7);
        makerOf(drawing).add(sessionPlace(ONE), files(4));
        await drawing.finishAll();
        expect([photos(ONE), box(ONE).making]).toEqual([[1, 2, 3], undefined]);
        expect(taken(ONE)).toBeLessThanOrEqual(ROOM);
        expect(said).toHaveBeenCalledExactlyOnceWith(noRoom(1));
        expect(everOver).toBe(false);
    });

    it.each([
        { sizes: [3.0, 2.8, 2.7, 2.5], picked: 3, kept: [1, 2] },
        { sizes: [1.5, 1.42, 1.38, 1.3], picked: 6, kept: [1, 2, 3, 4] },
        // A long screenshot, as wide as its words need at every step.
        { sizes: [2.5, 2.5, 2.5, 2.5], picked: 4, kept: [1, 2] },
    ])("lose the one just added where they came one by one: $sizes", async (one) => {
        const drawing = at(...one.sizes);
        const maker = makerOf(drawing);
        for (const file of files(one.picked)) {
            maker.add(sessionPlace(ONE), [file]);
            await drawing.finishAll();
        }
        expect([photos(ONE), box(ONE).making]).toEqual([one.kept, undefined]);
        expect(taken(ONE)).toBeLessThanOrEqual(ROOM);
        expect(said.mock.calls).toEqual(
            Array.from({ length: one.picked - one.kept.length }, () => [noRoom(1)]),
        );
        expect(everOver).toBe(false);
    });

    it("never lose one that was in the message before, nor one drawn on", async () => {
        const drawing = at(1.9, 1.9, 1.9, 1.9);
        const maker = makerOf(drawing);
        maker.add(sessionPlace(ONE), files(2));
        await drawing.finishAll();
        const byHand: PastedImage = { key: 1, format: "png", data: base64(3 * MB) };
        edit(ONE, { images: box(ONE).images.with(0, byHand) });
        maker.add(sessionPlace(ONE), files(2));
        await drawing.finishAll();
        expect(photos(ONE)).toEqual([undefined, 2]);
        expect(box(ONE).images[0]).toBe(byHand);
        expect(said).toHaveBeenCalledExactlyOnceWith(noRoom(2));
        expect(everOver).toBe(false);
    });

    it("stay where a pasted image alone is too much, which stays as well", async () => {
        const drawing = at(1.5, 1.4, 1.3, 1.2);
        const maker = makerOf(drawing);
        maker.add(sessionPlace(ONE), files(2));
        await drawing.finishAll();
        const image: PastedImage = { key: 9, format: "png", data: base64(5 * MB) };
        edit(ONE, { images: [...box(ONE).images, image] });
        maker.refit(sessionPlace(ONE));
        await drawing.finishAll();
        expect([photos(ONE), steps(ONE)]).toEqual([
            [1, 2, undefined],
            [LAST_STEP, LAST_STEP, undefined],
        ]);
        expect(box(ONE).images[2]).toBe(image);
        expect(box(ONE).making).toBeUndefined();
        expect(said).not.toHaveBeenCalled();
    });

    it("give way to an image pasted while they were made", async () => {
        const drawing = at(1.5, 1.4, 1.3, 1.2);
        const maker = makerOf(drawing);
        maker.add(sessionPlace(ONE), files(2));
        await drawing.finish();
        const image: PastedImage = { key: 9, format: "png", data: base64(4.5 * MB) };
        edit(ONE, { images: [...box(ONE).images, image] });
        await drawing.finishAll();
        expect(photos(ONE)).toEqual([1, undefined]);
        expect(box(ONE).images[1]).toBe(image);
        expect(taken(ONE)).toBeLessThanOrEqual(ROOM);
        expect(said).toHaveBeenCalledExactlyOnceWith(noRoom(1));
        expect(everOver).toBe(false);
    });
});

describe("photos the browser cannot open", () => {
    it("are left out and said once, and the others are added", async () => {
        const drawing = new Drawing();
        makerOf(drawing).add(sessionPlace(ONE), files(4));
        await drawing.finish();
        await drawing.finish({ unopened: "HEIC" });
        await drawing.finish({ unopened: "HEIC" });
        expect(said).not.toHaveBeenCalled();
        await drawing.finish();
        expect(photos(ONE)).toEqual([1, 4]);
        expect(said).toHaveBeenCalledExactlyOnceWith(
            "2 photos were not added: HEIC photos cannot be opened here.",
        );
    });

    it("leave no draft behind where they were all there was", async () => {
        const drawing = new Drawing();
        makerOf(drawing).add(sessionPlace(ONE), files(1));
        await drawing.finish({ unopened: null });
        expect(useStore.getState().drafts).toEqual({});
    });
});

describe("photos that are not read in time", () => {
    it("are left out and said in words of their own, and the others are added", async () => {
        const drawing = new Drawing();
        makerOf(drawing).add(sessionPlace(ONE), files(4));
        await drawing.finish({ late: true });
        await drawing.finish();
        await drawing.finish({ late: true });
        await drawing.finish({ unopened: "HEIC" });
        expect([photos(ONE), box(ONE).making]).toEqual([[2], undefined]);
        expect(said).toHaveBeenCalledExactlyOnceWith(
            [
                "1 photo was not added: HEIC photos cannot be opened here.",
                "2 photos were not added: they could not be read in time. If they are kept online, download them to the phone first.",
            ].join("\n"),
        );
    });
});

describe("whatever goes wrong at one message", () => {
    const BROKEN = new TypeError("no such thing");

    it("is said, and leaves nothing to wait for there, nor holds up the photos of another", async () => {
        const drawing = new Drawing();
        const broken = vi.fn(drawing.make);
        const maker = new PhotoMaker(broken, () => USUAL_MAX_BODY, said);
        maker.add(sessionPlace(ONE), files(3));
        maker.add(sessionPlace(OTHER), files(1));
        broken.mockRejectedValueOnce(BROKEN);
        await drawing.finish();
        await drawing.finishAll();
        expect([photos(ONE), box(ONE).making]).toEqual([[1], undefined]);
        expect([photos(OTHER), box(OTHER).making]).toEqual([[4], undefined]);
        expect(said).toHaveBeenCalledExactlyOnceWith(
            "2 photos were not added, as something went wrong: TypeError: no such thing",
        );
        // And the next ones are made there as ever.
        maker.add(sessionPlace(ONE), files(1));
        await drawing.finishAll();
        expect([photos(ONE), box(ONE).making]).toEqual([[1, 5], undefined]);
    });

    it("is said where only photos that are there were to be made smaller, which stay", async () => {
        const drawing = new Drawing();
        const broken = vi.fn(drawing.make);
        const maker = new PhotoMaker(broken, () => USUAL_MAX_BODY, said);
        maker.add(sessionPlace(ONE), files(2));
        await drawing.finishAll();
        const image: PastedImage = { key: 9, format: "png", data: base64(4.5 * MB) };
        edit(ONE, { images: [...box(ONE).images, image] });
        broken.mockRejectedValueOnce(BROKEN);
        maker.refit(sessionPlace(ONE));
        await settled();
        expect([photos(ONE), box(ONE).making]).toEqual([[1, 2, undefined], undefined]);
        expect(said).toHaveBeenCalledExactlyOnceWith(
            "The photos could not be made smaller: TypeError: no such thing",
        );
    });

    it("may be the draft itself, which refuses what was drawn", async () => {
        let words: Draft = NO_DRAFT;
        const change = vi.fn((some: Partial<Draft>) => {
            words = { ...words, ...some };
        });
        const place: DraftPlace = {
            key: "new",
            read: () => words,
            change,
            onChange: () => () => undefined,
        };
        const drawing = new Drawing();
        const maker = makerOf(drawing);
        maker.add(place, files(2));
        maker.add(sessionPlace(OTHER), files(1));
        change.mockImplementationOnce(() => {
            throw BROKEN;
        });
        await drawing.finishAll();
        expect(words).toEqual(NO_DRAFT);
        expect(photos(OTHER)).toEqual([3]);
        expect(said).toHaveBeenCalledExactlyOnceWith(
            "2 photos were not added, as something went wrong: TypeError: no such thing",
        );
    });

    it("brings back no draft whose session went meanwhile", async () => {
        const maker = new PhotoMaker(
            () => {
                useStore.setState({ projects: [], drafts: {} });
                return Promise.reject(BROKEN);
            },
            () => USUAL_MAX_BODY,
            said,
        );
        maker.add(sessionPlace(ONE), files(1));
        await settled();
        expect(useStore.getState().drafts).toEqual({});
        expect(said).toHaveBeenCalledOnce();
    });
});

describe("another box than a session's", () => {
    it("takes photos by saying where its draft is", async () => {
        let words: Draft = { ...NO_DRAFT, text: "Fix the header" };
        const place: DraftPlace = {
            key: "new",
            read: () => words,
            change: (change) => {
                words = { ...words, ...change };
            },
            onChange: () => () => undefined,
        };
        const drawing = new Drawing();
        makerOf(drawing).add(place, files(2));
        await drawing.finishAll();
        expect(words.text).toBe("Fix the header");
        expect(words.images.map(({ photo }) => photo?.id)).toEqual([1, 2]);
    });
});

describe("the browser's own chooser", () => {
    afterEach(() => {
        delete api.remote;
    });

    /** A field as a page has one, as far as the chooser needs it. */
    class Field extends EventTarget {
        type = "";
        accept = "";
        hidden = false;
        multiple = false;
        capture: string | null = null;
        files: File[] | null = null;
        opened = false;
        constructor(private readonly page: Set<Field>) {
            super();
        }
        setAttribute(name: string, value: string) {
            if (name === "capture") {
                this.capture = value;
            }
        }
        click() {
            this.opened = this.page.has(this);
        }
        remove() {
            this.page.delete(this);
        }
    }

    function page(): Set<Field> {
        const fields = new Set<Field>();
        vi.stubGlobal("document", {
            createElement: () => new Field(fields),
            body: { append: (field: Field) => void fields.add(field) },
        });
        vi.stubGlobal("window", new EventTarget());
        return fields;
    }

    const isChoosing = () => useStore.getState().choosingPhotos;

    const opened = (fields: Set<Field>) => {
        const [field, ...others] = fields;
        expect(others).toEqual([]);
        if (field === undefined) {
            throw new Error("no chooser was opened");
        }
        return field;
    };

    it("is asked for several images of the gallery, or for one of the camera behind", () => {
        const fields = page();
        choosePhotos("gallery", () => undefined);
        expect(opened(fields)).toMatchObject({
            type: "file",
            accept: "image/*",
            hidden: true,
            multiple: true,
            capture: null,
            opened: true,
        });
        // One that was closed without a word gives way to the next.
        choosePhotos("camera", () => undefined);
        expect(opened(fields)).toMatchObject({
            accept: "image/*",
            multiple: false,
            capture: "environment",
            opened: true,
        });
        expect(isChoosing()).toBe(true);
        opened(fields).dispatchEvent(new Event("cancel"));
        expect(fields.size).toBe(0);
        expect(isChoosing()).toBe(false);
    });

    it("hands on what was picked to whoever opened it, and leaves nothing in the page", () => {
        const fields = page();
        const picked: string[] = [];
        choosePhotos("gallery", (all) => picked.push(...all.map(({ name }) => name)));
        const field = opened(fields);
        field.files = files(2);
        field.dispatchEvent(new Event("change"));
        expect(picked).toEqual(["1.jpg", "2.jpg"]);
        expect(fields.size).toBe(0);
        expect(isChoosing()).toBe(false);
    });

    it.each([
        ["with the word it gives", "k3v9", "image/*,application/x-swarmed-k3v9"],
        ["for images alone where it gives none", null, "image/*"],
    ])("opens in the phone app once that has heard of it, %s", (_, word, accept) => {
        const fields = page();
        const opens: ((word: string | null) => void)[] = [];
        const announceChoice = (open: (word: string | null) => void) => void opens.push(open);
        api.remote = { app: { announceChoice } } as unknown as RemoteLink;
        choosePhotos("gallery", () => undefined);
        const field = opened(fields);
        expect(field.opened).toBe(false);
        expect(isChoosing()).toBe(true);
        for (const open of opens) {
            open(word);
        }
        expect(field).toMatchObject({ opened: true, accept });
        // The word goes with the field.
        field.dispatchEvent(new Event("cancel"));
        expect(fields.size).toBe(0);
    });

    it("counts as open until whoever opened it has the photos", () => {
        const fields = page();
        const during: boolean[] = [];
        choosePhotos("gallery", () => during.push(isChoosing()));
        opened(fields).dispatchEvent(new Event("change"));
        expect(during).toEqual([true]);
        expect(isChoosing()).toBe(false);
    });
});
