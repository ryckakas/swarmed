import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import opened from "../../crates/core/src/views/opened.html?raw";

// The page that a view opened in the browser is shown in, with its script run as a browser runs it.
// The core writes the page (`views/opened.rs`), and tests there what else is in it.

/** How long Open waits as the bar comes up. */
const READ_FIRST = 600;

/** An element of the page, as far as the script asks anything of one. */
class StandIn {
    hidden = false;
    disabled = false;
    textContent = "";
    focused = 0;
    readonly heard: (() => void)[] = [];
    readonly contentWindow = { told: [] as object[], postMessage: this.take.bind(this) };
    constructor(private readonly within: Record<string, StandIn> = {}) {}
    private take(message: object) {
        this.contentWindow.told.push(message);
    }
    querySelector = (what: string) => this.within[what] ?? null;
    addEventListener = (type: string, listener: () => void) => {
        expect(type).toBe("click");
        this.heard.push(listener);
    };
    focus = () => {
        this.focused += 1;
    };
    /** A press, which a button that is off does not hear. */
    press() {
        if (!this.disabled) {
            for (const listener of this.heard) {
                listener();
            }
        }
    }
}

/** The page as it stands before its view says anything. */
function page() {
    const [host, shown] = [new StandIn(), new StandIn()];
    const [open, dismiss, view] = [new StandIn(), new StandIn(), new StandIn()];
    const asked = new StandIn({ strong: host, code: shown });
    asked.hidden = true;
    const named: Record<string, StandIn> = { asked, open, dismiss };
    const sizes: Record<string, string> = {};
    const tabs: unknown[][] = [];
    let hear = (_event: object) => {};
    let load = (_event: object) => {};
    const own = {
        document: {
            getElementById: (id: string) => named[id],
            querySelector: (what: string) => (what === "iframe" ? view : null),
            addEventListener: (_type: string, listener: typeof load) => {
                load = listener;
            },
            documentElement: {
                style: {
                    setProperty: (name: string, value: string) => {
                        sizes[name] = value;
                    },
                },
            },
        },
        addEventListener: (_type: string, listener: typeof hear) => {
            hear = listener;
        },
        window: { open: (...how: unknown[]) => tabs.push(how) },
    };
    const [, script] = /<script>([\s\S]*?)<\/script>/.exec(opened) ?? [];
    new Function(...Object.keys(own), script as string)(...Object.values(own));
    return {
        asked,
        host,
        shown,
        open,
        dismiss,
        view,
        sizes,
        tabs,
        /** What `source` sends the page: its view, unless another is named. */
        says: (data: unknown, source: object = view.contentWindow) => hear({ source, data }),
        /** The view asks to have `address` opened. */
        asks: (address: unknown) =>
            hear({ source: view.contentWindow, data: { swarmedViewLink: address } }),
        loads: () => load({ target: view }),
    };
}

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

describe("the bar of a view opened in the browser", () => {
    it("opens exactly what it shows, once, and only after a moment", () => {
        const at = page();
        at.asks("https://example.test/a?b=1#c");
        expect(at.asked.hidden).toBe(false);
        expect(at.shown.textContent).toBe("https://example.test/a?b=1#c");
        vi.advanceTimersByTime(READ_FIRST - 1);
        at.open.press();
        expect([at.asked.hidden, at.tabs]).toEqual([false, []]);
        vi.advanceTimersByTime(1);
        expect(at.tabs).toEqual([]);
        at.open.press();
        expect(at.asked.hidden).toBe(true);
        expect(at.tabs).toEqual([[at.shown.textContent, "_blank", "noopener,noreferrer"]]);
        vi.runAllTimers();
        expect(at.tabs).toHaveLength(1);
    });

    it("waits anew each time it comes up", () => {
        const at = page();
        at.asks("https://one.example.test/");
        vi.advanceTimersByTime(READ_FIRST - 100);
        at.dismiss.press();
        at.asks("https://two.example.test/");
        vi.advanceTimersByTime(100);
        at.open.press();
        expect(at.tabs).toEqual([]);
        vi.advanceTimersByTime(READ_FIRST - 100);
        at.open.press();
        expect(at.tabs).toEqual([["https://two.example.test/", "_blank", "noopener,noreferrer"]]);
    });

    it("opens nothing when it is dismissed", () => {
        const at = page();
        at.asks("https://example.test/");
        vi.advanceTimersByTime(READ_FIRST);
        at.dismiss.press();
        vi.runAllTimers();
        expect([at.asked.hidden, at.tabs]).toEqual([true, []]);
    });

    it("keeps the address it shows until that is answered", () => {
        const at = page();
        at.asks("https://one.example.test/");
        vi.advanceTimersByTime(READ_FIRST);
        at.asks("https://two.example.test/");
        expect(at.host.textContent).toBe("one.example.test");
        expect(at.shown.textContent).toBe("https://one.example.test/");
        expect(at.open.disabled).toBe(false);
        at.open.press();
        expect(at.tabs).toEqual([["https://one.example.test/", "_blank", "noopener,noreferrer"]]);
    });

    it("hears nobody but the view", () => {
        const at = page();
        for (const other of [{}, new StandIn().contentWindow]) {
            at.says({ swarmedViewLink: "https://example.test/" }, other);
            at.says({ swarmedViewOnPaper: { width: 700, height: 900 } }, other);
        }
        expect(at.asked.hidden).toBe(true);
        expect(at.sizes).toEqual({});
    });

    it("does not come up for what is no web or mail address", () => {
        const at = page();
        for (const other of [
            "javascript:alert(1)",
            "data:text/html,hi",
            "file:///etc/hosts",
            "blob:https://example.test/1",
            "//example.test/",
            "example.test",
            "",
            // These begin as one, and cannot be read as one.
            "https://",
            "http:// example.test/",
            "https://exa mple.test/",
            "https://example.test:99999/",
            "https://[::1/",
            "mailto:",
            `https://${"a.".repeat(200)}example.test/`,
            // And these are no text at all.
            7,
            null,
            undefined,
            { href: "https://example.test/" },
            ["https://example.test/"],
        ]) {
            at.asks(other);
            expect(at.asked.hidden, String(other)).toBe(true);
        }
        for (const nothing of [null, undefined, "https://example.test/", 7]) {
            at.says(nothing);
        }
        expect(at.asked.hidden).toBe(true);
    });

    it.each([
        ["a plain one", "https://example.test/a", "example.test", "https://example.test/a"],
        [
            "a long name before it",
            `https://known.example.${"a".repeat(3000)}@other.example/`,
            "other.example",
            `https://known.example.${"a".repeat(3000)}@other.example/`,
        ],
        [
            "a name and a port before it",
            "https://known.example:443@other.example:8443/",
            "other.example:8443",
            "https://known.example:443@other.example:8443/",
        ],
        // As the browser reads it, and not as it was written.
        [
            "a slash the wrong way round",
            "HTTPS://Known.Example\\@other.example/",
            "known.example",
            "https://known.example/@other.example/",
        ],
        [
            "a letter that looks like another",
            "https://kn\u043ewn.example/",
            "xn--knwn-65d.example",
            "https://xn--knwn-65d.example/",
        ],
        ["a number in its own way", "http://0x7f.1/", "127.0.0.1", "http://127.0.0.1/"],
        [
            "mail, which goes to no host",
            "mailto:nobody@example.test?subject=hi",
            "",
            "mailto:nobody@example.test?subject=hi",
        ],
    ])("shows whose address it is beside the whole of it: %s", (_what, address, host, whole) => {
        const at = page();
        at.asks(address);
        expect([at.host.textContent, at.shown.textContent]).toEqual([host, whole]);
        vi.advanceTimersByTime(READ_FIRST);
        at.open.press();
        expect(at.tabs[0]?.[0]).toBe(whole);
    });
});

describe("the view in the page it is opened in", () => {
    it("is told to scroll and to say how large it is on paper, and has the keys", () => {
        const at = page();
        at.loads();
        expect(at.view.contentWindow.told).toEqual([
            { swarmedViewScrolls: true, swarmedViewPaper: 700, swarmedViewMeasure: true },
        ]);
        expect(at.view.focused).toBe(1);
    });

    it("has the keys again once the bar is answered, and not before", () => {
        for (const answer of ["open", "dismiss"] as const) {
            const at = page();
            // It can ask before it has loaded.
            at.asks("https://example.test/");
            at.loads();
            vi.advanceTimersByTime(READ_FIRST);
            expect(at.view.focused).toBe(0);
            at[answer].press();
            expect(at.view.focused).toBe(1);
        }
    });

    it("is as large on paper as it says, up to a limit", () => {
        const at = page();
        at.says({ swarmedViewOnPaper: { width: 812, height: 4321 } });
        expect(at.sizes).toEqual({ "--wide": "812px", "--tall": "4321px" });
        for (const size of [0, -1, Number.NaN, Number.POSITIVE_INFINITY, "900", null, undefined]) {
            at.says({ swarmedViewOnPaper: { width: size, height: size } });
        }
        expect(at.sizes).toEqual({ "--wide": "812px", "--tall": "4321px" });
        at.says({ swarmedViewOnPaper: { width: 700, height: 1e9 } });
        expect(at.sizes).toEqual({ "--wide": "700px", "--tall": "200000px" });
    });
});
