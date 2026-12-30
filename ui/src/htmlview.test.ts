import { describe, expect, it } from "vitest";
import {
    afterLoad,
    type BuiltView,
    dataGoesToShown,
    holdsBack,
    htmlInCode,
    htmlOf,
    INITIAL_FRAME,
    isShowHtmlTool,
    linksOut,
    needsNetwork,
    nextFrameSize,
    requestedHeight,
    requestedLink,
    shownHtml,
    splitPendingView,
    viewDocument,
    viewHeading,
    viewIdOf,
    withBuilt,
    withoutFailed,
} from "./htmlview";

const theme = {
    text: "#eee",
    muted: "#aaa",
    background: "#111",
    line: "#333",
    accent: "#8fb4ff",
    fontFamily: "system-ui",
    fontSize: "14px",
    dark: true,
};

type Heard = (event: { source: unknown; data: unknown }) => void;

/** A view's window as the API script sees it: its host, and what the script defines on it. */
interface ViewWindow {
    parent: unknown;
    swarmed?: { onData: (callback: (data: unknown) => void) => void };
}

/**
 * The body of the script a view's document has `words` in: from the `<script>` tag before them to
 * the `</script>` after them, as the document is built. Empty if there is none.
 */
function scriptWith(words: string, document: string): string {
    const at = document.indexOf(words);
    const open = "<script>";
    const start = document.lastIndexOf(open, at);
    const end = document.indexOf("</script>", at);
    return at === -1 || start === -1 || end === -1 ? "" : document.slice(start + open.length, end);
}

/**
 * Runs the API script of a view's document, with a stand-in window whose host is `host`, and
 * `parent` in the script's scope `scoped`, as an agent's own top-level binding of it would be.
 */
function runApi(document: string, scoped?: unknown) {
    const script = scriptWith("window.swarmed", document);
    const listeners: Heard[] = [];
    const host = { host: true };
    const view: ViewWindow = { parent: host };
    new Function("window", "parent", "addEventListener", "setTimeout", script)(
        view,
        scoped ?? host,
        (_type: string, listener: Heard) => listeners.push(listener),
        () => undefined,
    );
    const post = (source: unknown, data: unknown) => {
        for (const listener of listeners) {
            listener({ source, data });
        }
    };
    return { view, host, post };
}

/** What stands in for an element in the script's scope: only `matches` is asked of one there. */
class StandIn {
    matches = (_selector: string) => false;
}

/** A link in a view, as the script finds it under a click. */
class StandInLink extends StandIn {
    constructor(readonly href: string) {
        super();
    }
    override matches = (selector: string) => selector === "a[href]";
    getAttribute = () => this.href;
}

/**
 * Runs the script that measures a view, in a page scrolled down to `scrolled.y`, and returns what
 * its host, or another window, tells it with, how a link in it is pressed, and what it told its
 * host. The view is at the address `at`, and holds 1500 px of text in a frame 1000 px wide, which
 * is taller the narrower it is laid out, and something `widest` px wide.
 */
function runMeasure(scrolled: { y: number }, at = "swarmed-view://localhost/1", widest = 0) {
    const listeners: Heard[] = [];
    const clicks: ((event: object) => void)[] = [];
    const told: object[] = [];
    const host = { postMessage: (message: object) => told.push(message) };
    const root = {
        style: { overflowY: "", width: "" },
        clientHeight: 240,
        getBoundingClientRect: () => {
            const width = Number.parseInt(root.style.width, 10) || 1000;
            return { height: 1_500_000 / width };
        },
    };
    const body = { getBoundingClientRect: () => ({ left: 0 }), scrollWidth: widest };
    const page = { documentElement: root, body, styleSheets: [], querySelectorAll: () => [] };
    const place = {
        protocol: at.slice(0, at.indexOf(":") + 1),
        href: at,
        assign: (_to: string) => {},
    };
    place.assign = (to) => {
        place.href = to;
    };
    const own = {
        parent: host,
        document: page,
        location: place,
        Element: StandIn,
        innerHeight: 240,
        scrollX: 0,
        addEventListener: (type: string, listener: Heard) => {
            if (type === "message") {
                listeners.push(listener);
            }
            if (type === "click") {
                clicks.push(listener as (event: object) => void);
            }
        },
        ResizeObserver: class {
            observe() {}
        },
        scrollTo: ({ top }: { top: number }) => {
            scrolled.y = top;
        },
    };
    // Read as it is asked for, as the page's own is.
    const script = scriptWith("swarmedViewHeight", viewDocument("<p>hi</p>", theme)).replaceAll(
        "scrollY",
        "scrolled.y",
    );
    new Function("scrolled", ...Object.keys(own), script)(scrolled, ...Object.values(own));
    const tell = (data: unknown, source: unknown = host) => {
        for (const listener of listeners) {
            listener({ source, data });
        }
    };
    /**
     * Presses the words of a link to `href`, and says whether the browser was kept from following
     * it. The event names `target`, or else those words, as what was pressed.
     */
    const press = (href: string, target?: object) => {
        let kept = false;
        const preventDefault = () => {
            kept = true;
        };
        const words = new StandIn();
        // What is no element comes by too: a shadow root, the document and the window.
        const path = [words, new StandInLink(href), {}, target ?? new StandIn(), page, own];
        for (const listener of clicks) {
            listener({
                target: target ?? words,
                composedPath: () => path,
                defaultPrevented: false,
                preventDefault,
            });
        }
        return kept;
    };
    return { root, tell, press, told, place };
}

describe("viewDocument", () => {
    it("puts the fragment, untouched, between the theme and the height reporter", () => {
        const fragment = '<table id="t"><tr><td>1</td></tr></table><script>sort()</script>';
        const document = viewDocument(fragment, theme);
        expect(document.startsWith("<!doctype html>")).toBe(true);
        expect(document).toContain(fragment);
        expect(document).toContain("color-scheme: dark");
        expect(document.indexOf("--text: #eee")).toBeLessThan(document.indexOf(fragment));
        expect(document.indexOf("swarmedViewHeight")).toBeGreaterThan(document.indexOf(fragment));
    });
});

describe("requestedHeight", () => {
    it("reads a usable height and nothing else", () => {
        expect(requestedHeight({ swarmedViewHeight: 240 })).toBe(240);
        expect(requestedHeight({ swarmedViewHeight: -1 })).toBeNull();
        expect(requestedHeight({ swarmedViewHeight: "240" })).toBeNull();
        expect(requestedHeight("anything")).toBeNull();
        expect(requestedHeight(null)).toBeNull();
    });
});

describe("requestedLink", () => {
    it("reads the address a view asks to have opened, if it is one to ask about", () => {
        expect(requestedLink({ swarmedViewLink: "https://example.test/a?b=1" })).toEqual({
            host: "example.test",
            whole: "https://example.test/a?b=1",
        });
        expect(requestedLink({ swarmedViewLink: "file:///etc/passwd" })).toBeNull();
    });

    it("hears no other message as one", () => {
        for (const other of [{ swarmedViewHeight: 240 }, {}, "https://example.test/", 7, null]) {
            expect(requestedLink(other)).toBeNull();
        }
    });
});

describe("needsNetwork", () => {
    it("spots scripts, styles, images and requests by address", () => {
        expect(needsNetwork('<script src="https://cdn.example/chart.js"></script>')).toBe(true);
        expect(needsNetwork("<link href=//fonts.example/a.css rel=stylesheet>")).toBe(true);
        expect(needsNetwork("<style>@import 'x.css';</style>")).toBe(true);
        expect(needsNetwork("<script>fetch('/api')</script>")).toBe(true);
    });

    it("leaves a self-contained view alone", () => {
        expect(needsNetwork('<img src="data:image/png;base64,AAAA"><a href="#top">Top</a>')).toBe(
            false,
        );
        expect(needsNetwork("<svg><path d='M0 0'/></svg><script>let x = 1;</script>")).toBe(false);
    });

    it.each([
        ["in double quotes", '<a href="https://example.org/tides">Tides</a>'],
        ["in single quotes", "<a href='https://example.org/tides'>Tides</a>"],
        ["in no quotes", "<a href=https://example.org/tides>Tides</a>"],
        ["without a scheme", '<a href="//example.org/tides">Tides</a>'],
        ["in capitals", '<A HREF="HTTPS://EXAMPLE.ORG/">Tides</A>'],
        [
            "behind other attributes",
            '<a class="more" target=_blank href="https://example.org/">T</a>',
        ],
        ["before other attributes", '<a href="https://example.org/" rel="noopener" download>T</a>'],
        [
            "over several lines",
            '<a\n    class="more"\n    href =\n    "https://example.org/"\n>T</a>',
        ],
        [
            "behind a > in a value",
            `<a title="a > b" data-more='c > d' href="https://example.org/">T</a>`,
        ],
        [
            "behind a quote in a value without quotes",
            "<a title=it's href=https://example.org/>T</a>",
        ],
        ["of an area", '<map name="m"><area shape="rect" href="https://example.org/" /></map>'],
        ["in a drawing", '<svg><a xlink:href="https://example.org/"><path d="M0 0"/></a></svg>'],
        [
            "in a script",
            `<script>p.innerHTML = "<a href=\\"https://example.org/\\">T</a>";</script>`,
        ],
        [
            "whose address has another in it",
            '<a href="https://example.org/?u=url(https://a.example)">T</a>',
        ],
        ["twice", '<a href="https://example.org/">T</a> and <a href="https://example.com/">C</a>'],
    ])("leaves a link alone, %s", (_, html) => {
        expect(needsNetwork(html)).toBe(false);
    });

    it.each([
        ["a font", '<link href="https://fonts.example/a.css" rel="stylesheet">'],
        ["an image in the link", '<img src="https://example.org/tides.png" alt="">'],
        ["what a drawing uses", '<svg><use href="https://example.org/icons.svg#a"/></svg>'],
        ["a drawing's image", '<svg><image xlink:href="https://example.org/a.png"/></svg>'],
        ["a request", '<script>fetch("https://example.org/tides")</script>'],
        ["an import", "<style>@import 'https://example.org/a.css';</style>"],
        ["a style's image", "<style>p { background: url(https://example.org/a.png) }</style>"],
        [
            "an element that only begins as a link does",
            '<a-card href="https://example.org/a"></a-card>',
        ],
    ])("still spots %s beside a link and in it", (_, loads) => {
        const link = '<a href="https://example.org/">T</a>';
        expect(needsNetwork(`${link}${loads}`)).toBe(true);
        expect(needsNetwork(`${loads}${link}`)).toBe(true);
        expect(needsNetwork(`<a href="https://example.org/">${loads}</a>`)).toBe(true);
        expect(
            needsNetwork(`<a title=it's href=https://example.org/>T</a>${loads}<p>it's</p>`),
        ).toBe(true);
    });

    it("still spots what a link's own style loads", () => {
        const style = "background: url(https://example.org/a.png)";
        expect(needsNetwork(`<a href="https://example.org/" style="${style}">T</a>`)).toBe(true);
        expect(needsNetwork(`<a style='${style}' href='https://example.org/'>T</a>`)).toBe(true);
        // A value that looks like an attribute hides none that follows it.
        expect(needsNetwork(`<a title=' href="' style='${style}' alt='"'>T</a>`)).toBe(true);
    });

    it("reads HTML that is cut short in a moment, however long it is", () => {
        const long = 200_000;
        const began = performance.now();
        for (const piece of ["<a ", '<a "', "<a href='", "<a = ", '<a b="', "<a b "]) {
            expect(needsNetwork(piece.repeat(long))).toBe(false);
        }
        expect(needsNetwork(`<a ${" ".repeat(long)}`)).toBe(false);
        expect(needsNetwork(`<a href="${"b".repeat(long)}`)).toBe(false);
        expect(performance.now() - began).toBeLessThan(5000);
    });
});

describe("linksOut", () => {
    it("spots files a page links to, beside it or anywhere else", () => {
        expect(linksOut('<link rel="stylesheet" href="styles.css">')).toBe(true);
        expect(linksOut("<script src='app.js'></script>")).toBe(true);
        expect(linksOut("<img src=logo.png alt=Logo>")).toBe(true);
        expect(linksOut('<img srcset="logo@2x.png 2x">')).toBe(true);
        expect(linksOut('<a href="https://example.com/">Home</a>')).toBe(true);
        expect(linksOut("<style>body { background: url(paper.jpg) }</style>")).toBe(true);
        expect(linksOut("<style>@import 'theme.css';</style>")).toBe(true);
        expect(linksOut('<style>@import url("theme.css");</style>')).toBe(true);
    });

    it("leaves alone what is written in, and places in the page itself", () => {
        expect(
            linksOut(
                '<img src="data:image/png;base64,AAAA"><a href="#top">Top</a><a href="">Here</a>',
            ),
        ).toBe(false);
        expect(linksOut("<div style=\"background: url('data:image/svg+xml,<svg/>')\"></div>")).toBe(
            false,
        );
        expect(linksOut("<style>@import url(data:text/css,p{});</style>")).toBe(false);
        expect(linksOut("<svg><use href='#tick'/></svg><script>let x = 1;</script>")).toBe(false);
    });

    it("finds one out among many in", () => {
        expect(linksOut('<a href="#a">A</a><a href="#b">B</a><img src="c.png">')).toBe(true);
    });
});

describe("a whole document as a view", () => {
    it("is kept as written, with the theme first in its head and the height script after it", () => {
        const page =
            '<!doctype html>\n<html lang="en"><head><title>t</title></head><body><p>hi</p></body></html>';
        const shown = viewDocument(page, theme);
        expect(shown.startsWith('<!doctype html>\n<html lang="en"><head>\n<style>')).toBe(true);
        expect(shown).toContain("<title>t</title></head><body><p>hi</p></body></html>");
        expect(shown.indexOf("swarmedViewHeight")).toBeGreaterThan(shown.indexOf("</html>"));
        // Not wrapped a second time.
        expect(shown.match(/<html/g)).toHaveLength(1);
    });
});

describe("splitPendingView", () => {
    it("holds back a view that is still being written", () => {
        const text = "Here it is.\n\n```html-view\n<h3>Planets</h3>\n<table>";
        expect(splitPendingView(text)).toEqual({ shown: "Here it is.\n\n", pending: true });
        // Also while the language itself is still arriving.
        expect(splitPendingView("Look:\n```html-vi")).toEqual({ shown: "Look:\n", pending: true });
    });

    it("lets a finished view, other code and plain html through", () => {
        const done = "```html-view\n<p>hi</p>\n```\nThat is all";
        expect(splitPendingView(done)).toEqual({ shown: done, pending: false });
        const code = "```ts\nconst a = 1;";
        expect(splitPendingView(code)).toEqual({ shown: code, pending: false });
        expect(splitPendingView("```html\n<p>").pending).toBe(false);
        expect(splitPendingView("plain words").pending).toBe(false);
    });

    it("only holds back the last view of several", () => {
        const text = "```html-view\n<p>one</p>\n```\nand\n```html-view\n<p>tw";
        const { shown, pending } = splitPendingView(text);
        expect(pending).toBe(true);
        expect(shown).toBe("```html-view\n<p>one</p>\n```\nand\n");
    });
});

describe("the tool that shows HTML", () => {
    it("is recognised under any agent's prefix, and gives its HTML", () => {
        expect(isShowHtmlTool("mcp__swarmed__show_html")).toBe(true);
        expect(isShowHtmlTool("swarmed_show_html")).toBe(true);
        expect(isShowHtmlTool("show_html")).toBe(true);
        expect(isShowHtmlTool("Bash")).toBe(false);
        expect(htmlOf({ html: "<p>hi</p>", title: "t" })).toBe("<p>hi</p>");
        expect(htmlOf({})).toBe("");
    });
});

describe("nextFrameSize", () => {
    // Each request `gap` milliseconds after the one before.
    const grow = (heights: number[], gap = 16) =>
        heights.reduce(
            (size, wanted, index) => nextFrameSize(size, wanted, 12_000, 1000 + index * gap),
            INITIAL_FRAME,
        );

    it("follows a view as its content grows and shrinks", () => {
        expect(grow([400]).height).toBe(400);
        expect(grow([400, 900, 650]).height).toBe(650);
        expect(grow([400, 99_999]).height).toBe(12_000);
    });

    it("stops following a view that keeps asking for the same bit more", () => {
        // Content sized by the frame plus 24 pixels of padding: every answer provokes the next.
        const chased = grow([1976, 2000, 2024, 2048, 2072, 2096]);
        expect(chased.height).toBe(2024);
        // Uneven growth, as from rows being added, is followed all the way.
        expect(grow([300, 340, 400, 430, 500]).height).toBe(500);
    });

    it("holds a view that swings between two heights at the taller one", () => {
        // Two columns in a frame without a scrollbar, one column in a frame with one.
        const swung = grow([719, 1041, 719, 1041, 719, 1041, 719, 1041, 719]);
        expect(swung.height).toBe(1041);
        expect(holdsBack(swung, 12_000)).toBe(true);
        // A different height is still followed afterwards.
        expect(nextFrameSize(swung, 500, 12_000, 5000).height).toBe(500);
        // A reader folding a part away and opening it again, however often, is not a swing.
        const folded = grow([719, 400, 719, 400, 719, 400, 719, 400], 900);
        expect(folded.height).toBe(400);
        expect(holdsBack(folded, 12_000)).toBe(false);
    });

    it("says when a view is no longer followed", () => {
        expect(holdsBack(grow([400]), 12_000)).toBe(false);
        expect(holdsBack(grow([400, 99_999]), 12_000)).toBe(true);
        expect(holdsBack(grow([1976, 2000, 2024, 2048, 2072]), 12_000)).toBe(true);
    });
});

describe("the script that measures a view", () => {
    it("takes frame-relative heights out of the layout before it measures", () => {
        const shown = viewDocument("<p>hi</p>", theme);
        expect(shown).toContain('style.minHeight = "0"');
        expect(shown).toContain("vh|vmin|vmax");
    });

    it("keeps the view from scrolling up and down inside its frame", () => {
        const shown = viewDocument("<p>hi</p>", theme);
        expect(shown).toContain('root.style.overflowY = "hidden"');
        // A scrollbar along the bottom is counted into the height it asks for.
        expect(shown).toContain("innerHeight - root.clientHeight");
    });

    it("has it scroll once the host says so, and only the host", () => {
        const { root, tell } = runMeasure({ y: 0 });
        expect(root.style.overflowY).toBe("hidden");
        tell({ swarmedViewScrolls: true }, { another: "window" });
        tell({ swarmedViewScrolls: "yes" });
        tell(null);
        expect(root.style.overflowY).toBe("hidden");
        tell({ swarmedViewScrolls: true });
        expect(root.style.overflowY).toBe("auto");
    });

    it("shows its start once it is to stop, and goes on from where it was left after", () => {
        const scrolled = { y: 0 };
        const { root, tell } = runMeasure(scrolled);
        tell({ swarmedViewScrolls: false });
        tell({ swarmedViewScrolls: true });
        scrolled.y = 640;
        tell({ swarmedViewScrolls: false });
        expect([root.style.overflowY, scrolled.y]).toEqual(["hidden", 0]);
        // Said again, as to a document that has loaded, it changes nothing.
        tell({ swarmedViewScrolls: false });
        tell({ swarmedViewScrolls: true });
        expect([root.style.overflowY, scrolled.y]).toEqual(["auto", 640]);
        scrolled.y = 700;
        tell({ swarmedViewScrolls: true });
        expect(scrolled.y).toBe(700);
    });
});

describe("the script that says how large a view is on paper", () => {
    const measure = { swarmedViewMeasure: true };

    it("says nothing of it until its host names a width", () => {
        const { tell, told } = runMeasure({ y: 0 });
        tell(measure);
        tell({ swarmedViewPaper: 700, ...measure }, { another: "window" });
        expect(told.at(-1)).toEqual({ swarmedViewHeight: 1500 });
    });

    it("lays the view out at that width, and leaves it as it was", () => {
        const { root, tell, told } = runMeasure({ y: 0 });
        tell({ swarmedViewPaper: 700, ...measure });
        expect(told.at(-1)).toEqual({
            swarmedViewHeight: 1500,
            swarmedViewOnPaper: { width: 700, height: 2143 },
        });
        expect(root.style.width).toBe("");
    });

    it("takes the width that something wide in it needs, up to twice the paper's", () => {
        for (const [widest, width] of [
            [650, 700],
            [1000, 1000],
            [5000, 1400],
        ]) {
            const { tell, told } = runMeasure({ y: 0 }, undefined, widest);
            tell({ swarmedViewPaper: 700, ...measure });
            expect(told.at(-1)).toMatchObject({ swarmedViewOnPaper: { width } });
        }
    });
});

describe("the script that hands a view the agent's data", () => {
    const api = "window.swarmed = {";

    it("is defined before any of a fragment's own scripts, after the theme", () => {
        const fragment = "<div id=n></div><script>swarmed.onData((d) => draw(d))</script>";
        const shown = viewDocument(fragment, theme);
        expect(shown.indexOf(api)).toBeGreaterThan(shown.indexOf("--text: #eee"));
        expect(shown.indexOf(api)).toBeLessThan(shown.indexOf(fragment));
        expect(shown.indexOf("</head>")).toBeGreaterThan(shown.indexOf(api));
    });

    it("is defined in a whole document's head, before its own scripts", () => {
        const page =
            "<!doctype html><html><head><script>swarmed.onData(draw)</script></head><body></body></html>";
        const shown = viewDocument(page, theme);
        expect(shown.indexOf(api)).toBeGreaterThan(shown.indexOf("<head>"));
        expect(shown.indexOf(api)).toBeLessThan(shown.indexOf("swarmed.onData(draw)"));
        // Even where the document has no head of its own.
        const bare = viewDocument("<html><body><script>swarmed.onData(draw)</script>", theme);
        expect(bare.indexOf(api)).toBeLessThan(bare.indexOf("swarmed.onData(draw)"));
    });

    it("takes data only from its host, keeps the latest, and hands it to every callback", () => {
        const shown = viewDocument("<p>hi</p>", theme);
        // The host is taken before the agent's scripts run, which may name something `parent`.
        expect(shown).toContain("const host = window.parent;");
        expect(shown).toContain("event.source !== host");
        expect(shown).toContain('"swarmedViewData" in message');
        // A callback given once data has come is handed it at once.
        expect(shown).toContain("if (latest.has) hand(callback);");
        // One that throws stops none of the others.
        expect(shown).toContain("try { callback(latest.data); } catch");
    });

    it("runs, hands data to callbacks given before and after, and ignores other senders", () => {
        const { view, host, post } = runApi(viewDocument("<p>hi</p>", theme));
        const heard: unknown[] = [];
        view.swarmed?.onData(() => {
            throw new Error("a broken callback");
        });
        view.swarmed?.onData((data) => heard.push(["first", data]));
        post({}, { swarmedViewData: "from elsewhere" });
        post(host, { swarmedViewHeight: 3 });
        post(host, { swarmedViewData: { errors: 2 } });
        view.swarmed?.onData((data) => heard.push(["late", data]));
        post(host, { swarmedViewData: { errors: 5 } });
        expect(heard).toEqual([
            ["first", { errors: 2 }],
            ["late", { errors: 2 }],
            ["first", { errors: 5 }],
            ["late", { errors: 5 }],
        ]);
    });

    it("still hears its host once the agent's script gives `parent` a meaning of its own", () => {
        // `parent` in the script's scope is the agent's own, as a top-level `const parent`
        // would make it; then `var parent = …` replaces the window's.
        const { view, host, post } = runApi(viewDocument("<p>hi</p>", theme), { theirs: true });
        const heard: unknown[] = [];
        view.swarmed?.onData((data) => heard.push(data));
        view.parent = { theirs: true };
        post(host, { swarmedViewData: { errors: 1 } });
        post({ theirs: true }, { swarmedViewData: "not the host" });
        expect(heard).toEqual([{ errors: 1 }]);
    });
});

describe("a view opened in the browser with its data", () => {
    it("starts with the data written in, which no `</script>` in it can break out of", () => {
        const data = { note: "</script><img src=x onerror=alert(1)>", errors: [1, 2] };
        const opened = viewDocument("<p>hi</p>", theme, { sent: data });
        expect(opened).not.toContain("</script><img");
        expect(opened).toContain("\\u003c/script>");
        const { view } = runApi(opened);
        const heard: unknown[] = [];
        view.swarmed?.onData((sent) => heard.push(sent));
        expect(heard).toEqual([data]);
    });

    it("starts with none when it was sent none, as a view in its frame does", () => {
        const { view } = runApi(viewDocument("<p>hi</p>", theme));
        const heard: unknown[] = [];
        view.swarmed?.onData((sent) => heard.push(sent));
        expect(heard).toEqual([]);
        // Data that is `null` is data all the same.
        const { view: opened } = runApi(viewDocument("<p>hi</p>", theme, { sent: null }));
        opened.swarmed?.onData((sent) => heard.push(sent));
        expect(heard).toEqual([null]);
    });
});

describe("a fragment with a header in it", () => {
    it("is wrapped as a fragment, with the API before its scripts", () => {
        const fragment = "<header><h3>Errors</h3></header><script>swarmed.onData(draw)</script>";
        const shown = viewDocument(fragment, theme);
        expect(shown.startsWith("<!doctype html>")).toBe(true);
        expect(shown).toContain(fragment);
        expect(shown.indexOf("window.swarmed = {")).toBeLessThan(shown.indexOf(fragment));
        expect(shown.indexOf("</head>")).toBeLessThan(shown.indexOf(fragment));
        // A head or html tag with attributes is still one.
        const page = '<html lang="en"><head data-x="1"><title>t</title></head></html>';
        expect(
            viewDocument(page, theme).startsWith('<html lang="en"><head data-x="1">\n<style>'),
        ).toBe(true);
    });
});

describe("the script that measures a view again", () => {
    it("reports its height when its host asks, as a view that loaded out of sight is", () => {
        const shown = viewDocument("<p>hi</p>", theme);
        expect(shown).toContain("if (event.data.swarmedViewMeasure === true) report();");
    });
});

describe("a view's frames", () => {
    const built = (address: string, loaded = false): BuiltView => ({
        html: `<p>${address}</p>`,
        address,
        loaded,
    });
    const a = built("a", true);

    it("show the first document at once", () => {
        expect(withBuilt([], built("a"))).toEqual([built("a")]);
    });

    it("load a newer one beside the one shown, and a third in place of a second still loading", () => {
        expect(withBuilt([a], built("b"))).toEqual([a, built("b")]);
        expect(withBuilt([a, built("b")], built("c"))).toEqual([a, built("c")]);
    });

    it("leave the frame shown as it is when the same document is built again", () => {
        const frames = [a];
        expect(withBuilt(frames, built("a"))).toEqual([a]);
        // Back to what is shown while another loads: that one is not wanted any more.
        expect(withBuilt([a, built("b")], built("a"))).toEqual([a]);
        // The one loading built again keeps loading.
        const loading = [a, built("b")];
        expect(withBuilt(loading, built("b"))).toBe(loading);
    });

    it("give the shown one's place to the newer once it has loaded", () => {
        expect(afterLoad([a, built("b")], "b")).toEqual([built("b", true)]);
        // The first one loading is marked loaded, where it is.
        expect(afterLoad([built("a")], "a")).toEqual([a]);
        const frames = [a];
        expect(afterLoad(frames, "a")).toBe(frames);
    });

    it("change nothing when a document no longer there loads", () => {
        const frames = [a, built("c")];
        expect(afterLoad(frames, "b")).toBe(frames);
    });

    describe("one of which did not come", () => {
        const [ONE, OTHER] = ["0a".repeat(16), "0b".repeat(16)];
        const at = (id: string) => built(`https://views.swarmed.invalid/${id}`);

        it("keep the other, whichever it was", () => {
            const frames = [at(ONE), at(OTHER)];
            expect(withoutFailed(frames, OTHER)).toEqual([at(ONE)]);
            expect(withoutFailed(frames, ONE)).toEqual([at(OTHER)]);
            expect(withoutFailed([at(ONE)], ONE)).toEqual([]);
        });

        it("stay as they are for one that is none of theirs", () => {
            const frames = [at(ONE)];
            for (const view of [OTHER, "", ONE.slice(1), `x/${ONE}`]) {
                expect(withoutFailed(frames, view)).toBe(frames);
            }
        });
    });

    it("send data to the frame shown only once it has loaded the HTML the data is for", () => {
        expect(dataGoesToShown(a, "<p>a</p>")).toBe(true);
        expect(dataGoesToShown(built("a"), "<p>a</p>")).toBe(false);
        expect(dataGoesToShown(a, "<p>new</p>")).toBe(false);
        expect(dataGoesToShown(undefined, "<p>a</p>")).toBe(false);
    });
});

describe("a view's head", () => {
    it("says whose view it is, with the agent's title after it, or the words given", () => {
        expect(viewHeading(undefined, "Sentry errors", "agent")).toBe(
            "View from the agent: Sentry errors",
        );
        expect(viewHeading(undefined, null, "drone")).toBe("View from the drone, sandboxed");
        expect(viewHeading("/usage: Usage", "ignored", "agent")).toBe("/usage: Usage");
    });
});

describe("the view a call of the tool names", () => {
    it("is its id, if it gives one", () => {
        expect(viewIdOf({ id: "sentry", data: { errors: 1 } })).toBe("sentry");
        expect(viewIdOf({ html: "<p>hi</p>" })).toBeNull();
        expect(viewIdOf({ id: "" })).toBeNull();
        expect(viewIdOf({ id: 7 })).toBeNull();
        expect(viewIdOf(null)).toBeNull();
    });
});

describe("the script that hands a view's links to its host", () => {
    it("asks the host to open a web or mail link instead of going there", () => {
        const shown = viewDocument('<a href="https://example.test">read</a>', theme);
        expect(shown).toContain('addEventListener("click"');
        expect(shown).toContain("/^(?:https?|mailto):/i.test(link.href)");
        expect(shown).toContain("parent.postMessage({ swarmedViewLink: link.href }");
    });

    it("asks for a link inside a shadow root, of which the event names only the element around", () => {
        const { press, told } = runMeasure({ y: 0 });
        expect(press("https://example.test/", new StandIn())).toBe(true);
        expect(told.at(-1)).toEqual({ swarmedViewLink: "https://example.test/" });
    });

    it.each([
        "swarmed-view://localhost/1",
        "http://192.0.2.7:24288/0123456789abcdef0123456789abcdef",
        "https://views.swarmed.invalid/0123456789abcdef0123456789abcdef",
        "about:srcdoc",
    ])("goes to a place in the view itself, and asks nobody, at %s", (at) => {
        const { press, place, told } = runMeasure({ y: 0 }, at);
        const before = told.length;
        expect(press("#part")).toBe(true);
        expect(place.href).toBe(`${at}#part`);
        press(" #another");
        expect(place.href).toBe(`${at}#another`);
        expect(told).toHaveLength(before);
    });
});

describe("HTML shown from a script", () => {
    const page = '<!DOCTYPE html>\n<p class="a">It\'s `quoted` and costs $5</p>';

    it("is found in a constant the script hands to the tool", () => {
        const code = [
            'const HTML = `<!DOCTYPE html>\\n<p class="a">It\'s \\`quoted\\` and costs $5</p>`;',
            "",
            'return await tools.swarmed.show_html({ html: HTML, title: "t" });',
        ].join("\n");
        expect(htmlInCode(code)).toBe(page);
        expect(shownHtml("execute", { code })).toBe(page);
    });

    it("is found written straight into the call, in either kind of quote", () => {
        expect(
            htmlInCode('await tools.swarmed.show_html({ title: "t", html: "<p>\\u00e9</p>" })'),
        ).toBe("<p>é</p>");
        expect(htmlInCode("tools.swarmed.show_html({html:'<b>a\\'b</b>'})")).toBe("<b>a'b</b>");
    });

    it("is found in a constant whose name holds a dollar sign", () => {
        for (const name of ["$page", "page$", "a$b"]) {
            const code = `const ${name} = "<p>x</p>";\ntools.swarmed.show_html({ html: ${name} });`;
            expect(htmlInCode(code)).toBe("<p>x</p>");
        }
    });

    it("is taken from the constant of that name, not one whose name ends in it", () => {
        const code = [
            'const $page = "<p>no</p>";',
            'const xpage = "<p>no</p>";',
            'const page = "<p>yes</p>";',
            "tools.swarmed.show_html({ html: page });",
        ].join("\n");
        expect(htmlInCode(code)).toBe("<p>yes</p>");
    });

    it("is left alone where it cannot be read for certain", () => {
        // Built from pieces: what it comes to is not known without running it.
        const pieced = ["const h = `<p>$", "{x}</p>`; tools.swarmed.show_html({ html: h })"];
        expect(htmlInCode(pieced.join(""))).toBe("");
        expect(htmlInCode("tools.swarmed.show_html({ html: build() })")).toBe("");
        expect(shownHtml("execute", { code: "console.log(1)" })).toBe("");
        expect(shownHtml("Bash", { command: "echo show_html" })).toBe("");
        // The direct call still works as before.
        expect(shownHtml("mcp__swarmed__show_html", { html: "<p>hi</p>" })).toBe("<p>hi</p>");
    });
});
