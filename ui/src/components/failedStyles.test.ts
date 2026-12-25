import { describe, expect, it } from "vitest";
import { FailedStyles } from "./failedStyles";

/** A stylesheet's link in a page of names, in their order. */
class Link extends EventTarget {
    rel = "stylesheet";

    constructor(
        private readonly page: Page,
        readonly href: string,
    ) {
        super();
    }

    get isConnected() {
        return this.page.head.includes(this);
    }

    cloneNode() {
        return new Link(this.page, this.href);
    }

    replaceWith(link: Link) {
        this.page.head[this.page.head.indexOf(this)] = link;
    }
}

/** The part of a page that is used: what is in its head, and who hears what failed in it. */
class Page {
    head: Link[] = [];
    private note: (event: Event) => void = () => undefined;

    addEventListener(type: string, note: (event: Event) => void, capture: boolean) {
        // An error on a link is only heard on its way down.
        expect([type, capture]).toEqual(["error", true]);
        this.note = note;
    }

    /** The browser is done with a link: the page hears of a failure first, then the link. */
    ends(link: Link | undefined, how: "load" | "error") {
        if (how === "error") {
            this.note({ target: link } as unknown as Event);
        }
        link?.dispatchEvent(new Event(how));
    }
}

function page() {
    const drawn = new Page();
    const styles = new FailedStyles(drawn as unknown as Document);
    drawn.head = ["app.css", "phone.css", "own.css"].map((name) => new Link(drawn, name));
    return { drawn, styles, hrefs: () => drawn.head.map(({ href }) => href) };
}

describe("a stylesheet that could not be loaded", () => {
    it("is loaded again in its place, and waited for", async () => {
        const { drawn, styles, hrefs } = page();
        const [app, phone, own] = drawn.head;
        drawn.ends(phone, "error");
        let loaded = false;
        const again = styles.loadAgain().then(() => {
            loaded = true;
        });
        await Promise.resolve();
        expect(hrefs()).toEqual(["app.css", "phone.css", "own.css"]);
        expect([drawn.head[0], drawn.head[2]]).toEqual([app, own]);
        expect(drawn.head[1]).not.toBe(phone);
        expect(loaded).toBe(false);
        drawn.ends(drawn.head[1], "load");
        await again;
        // Nothing is left to load.
        const before = [...drawn.head];
        await styles.loadAgain();
        expect(drawn.head).toEqual(before);
    });

    it("says so when it fails once more, and is loaded again the next time", async () => {
        const { drawn, styles } = page();
        drawn.ends(drawn.head[1], "error");
        const again = styles.loadAgain();
        // Whoever asks meanwhile must not go on without it.
        const meanwhile = styles.loadAgain();
        drawn.ends(drawn.head[1], "error");
        await expect(again).rejects.toThrow("phone.css could not be loaded");
        await expect(meanwhile).rejects.toThrow("phone.css could not be loaded");
        const third = styles.loadAgain();
        drawn.ends(drawn.head[1], "load");
        await third;
    });

    it("is not waited for once it is no longer in the page", async () => {
        const { drawn, styles } = page();
        drawn.ends(drawn.head[1], "error");
        drawn.head.splice(1, 1);
        await styles.loadAgain();
        expect(drawn.head).toHaveLength(2);
    });

    it("is told from a script or a picture that failed", async () => {
        const { drawn, styles } = page();
        const picture = drawn.head[1];
        if (picture) {
            picture.rel = "icon";
        }
        drawn.ends(picture, "error");
        await styles.loadAgain();
        expect(drawn.head[1]).toBe(picture);
    });
});
