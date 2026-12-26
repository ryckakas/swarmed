import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { STEPS } from "./photos";
import { type Made, makeSmaller } from "./pixels";

const MINUTE = 60_000;

/** The browser's reader of files, which is done with one when the test says so. */
class Reader extends EventTarget {
    static last: Reader | null = null;
    result: string | null = null;
    error: unknown = null;
    given = false;
    readAsDataURL() {
        Reader.last = this;
    }
    abort() {
        this.given = true;
        this.ends("abort");
    }
    ends(how: "load" | "error" | "abort") {
        this.dispatchEvent(new Event(how));
        this.dispatchEvent(new Event("loadend"));
    }
}

/** An `<img>`, or a canvas that cannot be drawn on, as far as a photo needs either. */
class Element extends EventTarget {
    static image: Element | null = null;
    src = "";
    naturalWidth = 4000;
    naturalHeight = 3000;
    width = 0;
    height = 0;
    getContext = () => null;
    removeAttribute() {
        this.src = "";
    }
}

/** A photo kept online: not even its first bytes ever come. */
class Online extends File {
    override slice(): Blob {
        return { arrayBuffer: () => new Promise(() => undefined) } as unknown as Blob;
    }
}

const online = () => new Online(["?"], "far.jpg", { type: "image/jpeg" });

/** Has `photo` made smaller; `made` stays `null` until something came of it. */
function making(photo: Blob) {
    const givenUp = new AbortController();
    const one = { made: null as Made | null, giveUp: () => givenUp.abort() };
    void makeSmaller(photo, STEPS[0], givenUp.signal).then((made) => {
        one.made = made;
    });
    return one;
}

const pass = (time: number) => vi.advanceTimersByTimeAsync(time);

beforeEach(() => {
    vi.useFakeTimers();
    vi.stubGlobal("FileReader", Reader);
    vi.stubGlobal("document", {
        createElement: (name: string) => {
            const element = new Element();
            if (name === "img") {
                Element.image = element;
            }
            return element;
        },
    });
});
afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
});

describe("reading a photo", () => {
    it("is given up after two minutes, and says so without reading any more of it", async () => {
        const one = making(online());
        await pass(2 * MINUTE - 1);
        expect(one.made).toBeNull();
        await pass(1);
        expect(one.made).toEqual({ late: true });
        expect(Reader.last?.given).toBe(true);
        expect(vi.getTimerCount()).toBe(0);
    });

    it("has no limit once it is read: drawing takes what it takes", async () => {
        const one = making(online());
        await pass(2 * MINUTE - 1);
        Object.assign(Reader.last ?? {}, { result: "data:image/jpeg;base64,AAAA" });
        Reader.last?.ends("load");
        await pass(0);
        expect(Element.image?.src).toBe("data:image/jpeg;base64,AAAA");
        expect(vi.getTimerCount()).toBe(0);
        await pass(10 * MINUTE);
        expect(one.made).toBeNull();
    });

    it("is given up at once where the photo was taken off, though not a byte of it came", async () => {
        const one = making(online());
        await pass(1000);
        one.giveUp();
        await pass(0);
        expect(one.made).toEqual({ unopened: null });
        expect(vi.getTimerCount()).toBe(0);
    });

    it("says the format as before where it failed for another reason", async () => {
        const heic = new Uint8Array([0, 0, 0, 24, ...new TextEncoder().encode("ftypheic")]);
        const one = making(new File([heic], "one.heic", { type: "image/heic" }));
        Reader.last?.ends("error");
        vi.useRealTimers();
        await vi.waitFor(() => expect(one.made).toEqual({ unopened: "HEIC" }));
    });
});
