// The document an agent's HTML fragment is shown in. Pure, so it can be tested.

import { type AskedAddress, askedAddress } from "./askedAddress";

/** The language a fenced code block names to be shown as a view instead of as code. */
export const VIEW_LANGUAGE = "html-view";

/** The language of ordinary HTML code, which can be shown as a view when the reader asks. */
export const HTML_LANGUAGE = "html";

/** An attribute as a browser reads it: its name, and a value in quotes of either kind or in none. */
const ATTRIBUTE = /([^\s/>=]+)(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s"'>][^\s>]*))?/g;
/**
 * The tag of a link up to its end, which no `>` within a value is. It asks for no end, so that there
 * is none to look for again and again in HTML that is cut short.
 */
const LINK_TAG = new RegExp(`<a(?:rea)?(?=[\\s/])(?:[\\s/=]|${ATTRIBUTE.source})*`, "gi");

/** `html` without the addresses its links lead to, and with all else that their tags have. */
function withoutLinks(html: string): string {
    return html.replace(LINK_TAG, (tag) =>
        tag.replace(ATTRIBUTE, (attribute, name) =>
            /^(?:xlink:)?href$/i.test(name) ? "" : attribute,
        ),
    );
}

/**
 * Whether the HTML asks for something from the network: a script, style, image or font by
 * address, or a request of its own. A view cannot reach the network, so that part stays empty.
 * The address of an `<a>` or an `<area>` is only a link: nothing is loaded from there.
 */
export function needsNetwork(html: string): boolean {
    return /(?:src|href)\s*=\s*["']?(?:https?:)?\/\/|@import|url\(\s*["']?https?:|\bfetch\s*\(/i.test(
        withoutLinks(html),
    );
}

/** An address that loads nothing: one written in (`data:`), or a place in the page itself. */
function inPage(address: string): boolean {
    const trimmed = address.trim();
    return trimmed === "" || trimmed.startsWith("#") || /^data:/i.test(trimmed);
}

/** An attribute that names a file by address, with its value however it is quoted. */
const LINKING_ATTRIBUTE = /\b(?:src|srcset|href)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))/gi;
/** An address in a stylesheet, quoted or not. */
const STYLE_ADDRESS = /url\(\s*(?:"([^"]*)"|'([^']*)'|([^)\s]*))\s*\)/gi;
/** A stylesheet's import, by `url(…)` or a string. */
const STYLE_IMPORT = /@import\s+(?:url\(\s*)?(?:"([^"]*)"|'([^']*)'|([^)\s;]*))/gi;

/** Whether any address `pattern` finds in `html` would be loaded from somewhere. */
function anyOut(html: string, pattern: RegExp): boolean {
    for (const found of html.matchAll(pattern)) {
        const address = found[1] ?? found[2] ?? found[3] ?? "";
        if (!inPage(address)) {
            return true;
        }
    }
    return false;
}

/**
 * Whether a page links to a file beside it or anywhere else: a `src`, `srcset` or `href`, a
 * stylesheet's `url(…)` or an `@import` that is not written in as a `data:` address or a place
 * in the page (`#…`). A preview of a changed page loads none of them, so they are missing from
 * it.
 */
export function linksOut(html: string): boolean {
    return (
        anyOut(html, LINKING_ATTRIBUTE) || anyOut(html, STYLE_ADDRESS) || anyOut(html, STYLE_IMPORT)
    );
}

/** Whether `name` is Swarmed's own tool for showing HTML, however the agent prefixes it. */
export function isShowHtmlTool(name: string): boolean {
    return /(?:^|_)show_html$/.test(name);
}

/** The HTML a call of that tool asks to show; empty if it gave none. */
export function htmlOf(input: unknown): string {
    const html =
        typeof input === "object" && input !== null ? (input as { html?: unknown }).html : "";
    return typeof html === "string" ? html : "";
}

/**
 * The view a call of that tool names, which it shows under that name or updates; `null` if it
 * names none.
 */
export function viewIdOf(input: unknown): string | null {
    const id = typeof input === "object" && input !== null ? (input as { id?: unknown }).id : null;
    return typeof id === "string" && id !== "" ? id : null;
}

const ESCAPES: Record<string, string> = {
    n: "\n",
    t: "\t",
    r: "\r",
    b: "\b",
    f: "\f",
    v: "\v",
    "0": "\0",
};

/** What the escape starting at `source[at]`, just past its backslash, stands for, and its length. */
function unescapeAt(source: string, at: number): [text: string, length: number] {
    const char = source.charAt(at);
    const hex = (digits: number): [string, number] | null => {
        const code = Number.parseInt(source.slice(at + 1, at + 1 + digits), 16);
        return Number.isNaN(code) ? null : [String.fromCharCode(code), 1 + digits];
    };
    if (char === "u") {
        return hex(4) ?? ["u", 1];
    }
    if (char === "x") {
        return hex(2) ?? ["x", 1];
    }
    // A backslash before a line break joins the lines; before anything else it is that thing.
    return [char === "\n" ? "" : (ESCAPES[char] ?? char), 1];
}

/**
 * The value of the JavaScript string that starts at `source[at]`, which is its opening quote or
 * backtick. `null` if it is not a plain string: one with a `${…}` in it, or one that never ends.
 */
function stringAt(source: string, at: number): string | null {
    const quote = source.charAt(at);
    if (!"`'\"".includes(quote) || quote === "") {
        return null;
    }
    let value = "";
    let index = at + 1;
    while (index < source.length) {
        const char = source.charAt(index);
        if (char === quote) {
            return value;
        }
        if (quote === "`" && char === "$" && source.charAt(index + 1) === "{") {
            return null;
        }
        if (char === "\\") {
            const [text, length] = unescapeAt(source, index + 1);
            value += text;
            index += 1 + length;
        } else {
            value += char;
            index += 1;
        }
    }
    return null;
}

/** A regular expression's source that matches `text` exactly, whatever characters it holds. */
function literally(text: string): string {
    return text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

/**
 * The HTML a piece of JavaScript hands to Swarmed's tool. Some agents do not call their tools
 * directly: they write a short script that does, as `tools.swarmed.show_html({ html: … })`,
 * with the HTML as a string there or in a constant above it. Empty if it is not found.
 */
export function htmlInCode(code: string): string {
    const call = /show_html\s*\(\s*\{[\s\S]*?\bhtml\s*:\s*/.exec(code);
    if (!call) {
        return "";
    }
    const at = call.index + call[0].length;
    const direct = stringAt(code, at);
    if (direct !== null) {
        return direct;
    }
    const name = /^[A-Za-z_$][\w$]*/.exec(code.slice(at))?.[0];
    // Not `\b` before the name: it counts `$` as no part of a word, so it would refuse `$page`
    // and find `page` inside `$page`.
    const declared = name ? new RegExp(`(?<![\\w$])${literally(name)}\\s*=\\s*`).exec(code) : null;
    return declared ? (stringAt(code, declared.index + declared[0].length) ?? "") : "";
}

/**
 * The HTML a tool call asks to show, whichever way the agent made the call; empty if the call
 * is not one that shows HTML.
 */
export function shownHtml(name: string, input: unknown): string {
    if (isShowHtmlTool(name)) {
        return htmlOf(input);
    }
    const code =
        typeof input === "object" && input !== null ? (input as { code?: unknown }).code : "";
    return typeof code === "string" && code.includes("show_html") ? htmlInCode(code) : "";
}

const FENCE = /^ {0,3}(`{3,}|~{3,})\s*([^\s`]*)/;

interface OpenFence {
    /** Where its line starts in the text. */
    at: number;
    marker: string;
    language: string;
}

/** Whether `line` closes a fence opened with `marker`: the same character, at least as many. */
function closes(line: string, marker: string): boolean {
    const trimmed = line.trim();
    return trimmed.startsWith(marker) && trimmed.replaceAll(marker.charAt(0), "") === "";
}

/** The code fence that is still open where `text` ends, if one is. */
function openFence(text: string): OpenFence | null {
    let open: OpenFence | null = null;
    let at = 0;
    for (const line of text.split("\n")) {
        const fence = FENCE.exec(line);
        if (open === null && fence) {
            open = { at, marker: fence[1] ?? "", language: fence[2] ?? "" };
        } else if (open !== null && closes(line, open.marker)) {
            open = null;
        }
        at += line.length + 1;
    }
    return open;
}

/** Whether a fence names the view language, or the start of its name while that is being written. */
function namesView(language: string): boolean {
    return language.length > "html".length && VIEW_LANGUAGE.startsWith(language);
}

/**
 * A reply that is still being written, cut where a view starts that is not finished yet:
 * `shown` is everything before it and `pending` says a view is on its way. The half-written
 * HTML is held back, so the reader sees a view appear whole instead of its source scrolling by.
 */
export function splitPendingView(text: string): { shown: string; pending: boolean } {
    const open = openFence(text);
    if (open === null || !namesView(open.language)) {
        return { shown: text, pending: false };
    }
    return { shown: text.slice(0, open.at), pending: true };
}

/** The message a view sends its host when its height changes. */
export interface HeightMessage {
    swarmedViewHeight: number;
}

/** The message a view sends its host when a link in it is pressed. */
export interface LinkMessage {
    swarmedViewLink: string;
}

/**
 * The message the host posts into a view with the data the agent last sent it, which the view's
 * script is handed through `swarmed.onData`: when the data changes, and each time the view loads.
 */
export interface DataMessage {
    swarmedViewData: unknown;
}

/**
 * The message the host posts into a view to hear its height again: a view that loaded out of
 * sight, to take the place of the one shown, said its height while no one listened to it.
 */
export interface MeasureMessage {
    swarmedViewMeasure: true;
}

/**
 * The message the host posts into a view to have it scroll inside its frame, which it does not by
 * itself, or to stop that again, as one does that no longer fills a phone's screen. Stopped, it
 * shows its start, and goes on from where it was left once it scrolls again.
 */
export interface ScrollsMessage {
    swarmedViewScrolls: boolean;
}

/** The address a view asks its host to open, if `data` is that message and it is one to ask about. */
export function requestedLink(data: unknown): AskedAddress | null {
    return askedAddress((data as Partial<LinkMessage> | null)?.swarmedViewLink);
}

/** The colours and type a view starts with, taken from the app's theme. */
export interface ViewTheme {
    text: string;
    muted: string;
    background: string;
    line: string;
    accent: string;
    fontFamily: string;
    fontSize: string;
    dark: boolean;
}

// Runs inside the view. First it takes the frame's own height out of the view's layout: a rule
// like "min-height: 100vh" makes the content as tall as the frame, the frame is then made as
// tall as the content plus its margins, and the two chase each other upwards. Then it tells the
// host how tall the content is, now and whenever it changes, so the frame fits it.
//
// The view never scrolls up and down inside its frame, because the frame is as tall as it. Where
// scrollbars take up room, as they do on a Mac with a mouse, one appearing makes the view
// narrower, a view that lays itself out by its width then changes height, the frame follows, the
// scrollbar goes, and it all starts again: the view flickers between two layouts. So the
// scrollbar is never shown, and one along the bottom of a view that is too wide is counted into
// the height. The host says so when it stops following a view, which may then scroll again, and as
// one fills a phone's screen, and says when that is over (`ScrollsMessage`). A view that loaded
// out of sight is asked for its height once it is shown (`MeasureMessage`).
// Test a change here in Safari with "Always show scroll bars": Chromium does not show the loop.
//
// Printing lays a page out anew, by the width of the paper, and leaves a view no time to say how
// tall it is then. So a host that may be printed names a width beforehand (`swarmedViewPaper`), as
// the page round a view opened in the browser does (`views/opened.html` in the core). It is then
// told with each height how large the view is on paper (`swarmedViewOnPaper`): at that width, or
// at what the view needs at least, up to twice as much. Browsers shrink a page that is wider than
// the paper, each only so far, and what still does not fit is cut off at the edge. The view is laid
// out like that and back at once, before anything is drawn.
//
// Last, a click on a web or mail link is handed to the host, which shows the address and opens
// it in the user's browser once they agree. The frame cannot go there itself: it may not leave
// its own origin, nor open a window. The link is looked for along the whole way the click came: of
// one inside a shadow root, the event's target is only the element around it. To a place in the view
// (`#…`) it goes itself, from whatever address it was loaded. Whole, such a link is a web link to the
// view's own address where that is one, and must not be handed on. In a view opened in the browser,
// which has no address of its own, the browser would look for the place in the page round it.
const REPORT_HEIGHT = `(() => {
    const FRAME_UNITS = /\\d\\s*(?:[sld]?vh|vmin|vmax)\\b/;
    const tame = (style) => {
        if (FRAME_UNITS.test(style.minHeight)) style.minHeight = "0";
        if (FRAME_UNITS.test(style.height)) style.height = "auto";
    };
    const walk = (rules) => {
        for (const rule of rules) {
            if (rule.style) tame(rule.style);
            if (rule.cssRules) walk(rule.cssRules);
        }
    };
    const tameAll = () => {
        for (const sheet of document.styleSheets) {
            try { walk(sheet.cssRules); } catch {}
        }
        for (const element of document.querySelectorAll("[style]")) tame(element.style);
    };
    const root = document.documentElement;
    const goTo = (top) => scrollTo({ top, behavior: "instant" });
    const tall = () => Math.ceil(root.getBoundingClientRect().height);
    let paper = 0;
    const onPaper = () => {
        const { body } = document;
        const before = root.style.width;
        const at = scrollY;
        root.style.width = paper + "px";
        const needs = Math.ceil(body.getBoundingClientRect().left + scrollX) + body.scrollWidth;
        const width = Math.min(Math.max(paper, needs), 2 * paper);
        root.style.width = width + "px";
        const height = tall();
        root.style.width = before;
        if (scrollY !== at) goTo(at);
        return { width, height };
    };
    const report = () => parent.postMessage(
        {
            swarmedViewHeight: tall() + Math.max(0, innerHeight - root.clientHeight),
            ...(paper > 0 && { swarmedViewOnPaper: onPaper() }),
        },
        "*",
    );
    addEventListener("click", (event) => {
        const link = event.composedPath().find((one) => one instanceof Element && one.matches("a[href]"));
        if (!link || event.defaultPrevented) return;
        const to = link.getAttribute("href").trim();
        if (to.startsWith("#")) {
            event.preventDefault();
            location.assign(location.href.replace(/#.*/, "") + to);
            return;
        }
        if (typeof link.href !== "string") return;
        if (!/^(?:https?|mailto):/i.test(link.href)) return;
        event.preventDefault();
        parent.postMessage({ swarmedViewLink: link.href }, "*");
    });
    root.style.overflowY = "hidden";
    let left = 0;
    const scrolls = (does) => {
        if (does === (root.style.overflowY === "auto")) return;
        if (!does) left = scrollY;
        root.style.overflowY = does ? "auto" : "hidden";
        if (left) goTo(does ? left : 0);
    };
    addEventListener("message", (event) => {
        if (event.source !== parent || !event.data) return;
        if (typeof event.data.swarmedViewScrolls === "boolean") scrolls(event.data.swarmedViewScrolls);
        if (event.data.swarmedViewPaper > 0) paper = event.data.swarmedViewPaper;
        if (event.data.swarmedViewMeasure === true) report();
    });
    tameAll();
    new ResizeObserver(report).observe(root);
    addEventListener("load", () => { tameAll(); report(); });
    report();
})();`;

// Runs inside the view before any of the agent's own scripts: what a view the agent keeps up to
// date redraws itself by. `swarmed.onData(callback)` hands `callback` the data the agent last
// sent, at once if some has come, and again each time more comes, without the view loading
// again. Only its host's messages count: the host is taken before the agent's scripts run, which
// may give `parent` a meaning of their own. A callback that throws stops none of the others, and
// is still reported in the view's console. `latest` is where it starts: no data, or the data a
// copy opened in the browser is built with (`embeddedData`).
function viewApi(latest: string): string {
    return `(() => {
    const host = window.parent;
    const callbacks = [];
    let latest = ${latest};
    const hand = (callback) => {
        try { callback(latest.data); } catch (error) { setTimeout(() => { throw error; }); }
    };
    window.swarmed = {
        onData(callback) {
            if (typeof callback !== "function") return;
            callbacks.push(callback);
            if (latest.has) hand(callback);
        },
    };
    addEventListener("message", (event) => {
        const message = event.data;
        if (event.source !== host || typeof message !== "object" || message === null) return;
        if (!("swarmedViewData" in message)) return;
        latest = { has: true, data: message.swarmedViewData };
        for (const callback of callbacks.slice()) hand(callback);
    });
})();`;
}

/** Where `viewApi` starts in a view that is sent its data in messages: with none. */
const NO_DATA = "{ has: false, data: undefined }";

/**
 * Where `viewApi` starts in a copy of a view opened with its data: with that data, written into
 * the script. Its JSON is JavaScript as it is; every `<` is escaped, so nothing in the data, such
 * as a `</script>`, can end the script or start a tag.
 */
function embeddedData(data: unknown): string {
    const json = (JSON.stringify(data) ?? "null").replaceAll("<", "\\u003c");
    return `{ has: true, data: ${json} }`;
}

/** What every view starts from: the app's colours and type, which its own styles may override. */
function baseStyle(theme: ViewTheme): string {
    return `<style>
:root {
    color-scheme: ${theme.dark ? "dark" : "light"};
    --text: ${theme.text};
    --muted: ${theme.muted};
    --background: ${theme.background};
    --line: ${theme.line};
    --accent: ${theme.accent};
}
html { font: ${theme.fontSize} / 1.5 ${theme.fontFamily}; }
body { margin: 0; padding: 12px; color: var(--text); background: var(--background); }
table { border-collapse: collapse; }
th, td { padding: 4px 12px; border-bottom: 1px solid var(--line); text-align: left; }
a { color: var(--accent); }
button, input, select { font: inherit; color: inherit; }
</style>`;
}

/**
 * Where a whole document's own content starts: after its `<head>` tag, else its `<html>` tag.
 * Only those tags themselves: a fragment with a `<header>` in it is no document.
 */
function documentStart(html: string): number | null {
    const tag = /<head(?:\s[^>]*)?>/i.exec(html) ?? /<html(?:\s[^>]*)?>/i.exec(html);
    return tag ? tag.index + tag[0].length : null;
}

/**
 * The document a view is shown as. A fragment is wrapped in one: the app's colours and type as
 * a starting point and the script that hands it the agent's data, then the fragment as written,
 * then the script that reports the height. A whole document, such as a file the agent was asked
 * to show, is kept as it is and given the same three things. A view in its frame is sent its
 * data in messages; a copy opened in the browser, which has no host to send them, is built with
 * the data last sent written in (`data`), if there was any.
 */
export function viewDocument(html: string, theme: ViewTheme, data?: { sent: unknown }): string {
    const report = `<script>${REPORT_HEIGHT}</script>`;
    const api = viewApi(data === undefined ? NO_DATA : embeddedData(data.sent));
    const head = `${baseStyle(theme)}\n<script>${api}</script>`;
    const at = documentStart(html);
    if (at !== null) {
        // A script after the closing tags still runs: the parser puts it in the body.
        return `${html.slice(0, at)}\n${head}${html.slice(at)}\n${report}`;
    }
    return `<!doctype html>
<html>
<head>
<meta charset="utf-8">
${head}
</head>
<body>
${html}
${report}
</body>
</html>`;
}

/** How a view's frame has been sized so far: its height, and how it last grew. */
export interface FrameSize {
    height: number;
    /** By how much the height last went up, and how many times in a row by that much. */
    step: number;
    repeats: number;
    /** Whether the view was found to be chasing its own frame, and is no longer followed up. */
    chasing: boolean;
    /** The height before this one, and how many times in a row the view went straight back to it. */
    before: number;
    flips: number;
    /** When the height last changed, in milliseconds. */
    at: number;
    /** The lower of two heights the view was found to swing between, which is no longer taken. */
    refused: number | null;
}

export const INITIAL_FRAME: FrameSize = {
    height: 120,
    step: 0,
    repeats: 0,
    chasing: false,
    before: 0,
    flips: 0,
    at: 0,
    refused: null,
};

/** After this many equal steps upwards a view is taken to be chasing its own frame. */
const RUNAWAY_STEPS = 3;

/** After going back and forth between two heights this many times a view is held at the taller. */
const SWING_FLIPS = 4;

/**
 * A view only swings if it goes back within this long, in milliseconds: a frame and its view
 * answer each other at once, while a reader opening and closing a part of the view takes longer.
 */
const SWING_WITHIN = 400;

/** Whether the frame no longer follows everything its view asks for, so the view must scroll. */
export function holdsBack(size: FrameSize, limit: number): boolean {
    return size.chasing || size.refused !== null || size.height >= limit;
}

/**
 * The frame's size if the view is swinging between two heights, else `null`. A view laid out by
 * its width can be shorter in a frame that is taller, so each answer undoes the last: it is
 * held at the taller height, where all of it shows, and the shorter one is not taken again.
 */
function swinging(size: FrameSize, height: number, now: number): FrameSize | null {
    if (height === size.refused) {
        return size;
    }
    if (height !== size.before || now - size.at > SWING_WITHIN) {
        return null;
    }
    const flips = size.flips + 1;
    if (flips < SWING_FLIPS) {
        return { ...size, height, before: size.height, flips, at: now, step: 0, repeats: 0 };
    }
    const taller = Math.max(height, size.height);
    return { ...size, height: taller, refused: Math.min(height, size.height), flips: 0, at: now };
}

/**
 * The frame's size once its view asks for `wanted`, at most `limit`. A view that keeps asking
 * for the same little bit more is sizing itself by the frame it is in, so each answer only
 * provokes the next request: after a few of those the frame is not made taller again. One that
 * swings between two heights is held at the taller. `now` is the time in milliseconds.
 */
export function nextFrameSize(
    size: FrameSize,
    wanted: number,
    limit: number,
    now: number,
): FrameSize {
    const height = Math.min(wanted, limit);
    if (height === size.height) {
        return size;
    }
    const swung = swinging(size, height, now);
    if (swung !== null) {
        return swung;
    }
    const moved = { ...size, before: size.height, flips: 0, at: now };
    const step = height - size.height;
    if (step < 0) {
        return { ...moved, height, step: 0, repeats: 0 };
    }
    if (size.chasing) {
        return size;
    }
    const repeats = step === size.step ? size.repeats + 1 : 1;
    return repeats >= RUNAWAY_STEPS
        ? { ...size, chasing: true }
        : { ...moved, height, step, repeats };
}

/** The height a view asks for, if `data` is its message and the height is usable. */
export function requestedHeight(data: unknown): number | null {
    const height = (data as Partial<HeightMessage> | null)?.swarmedViewHeight;
    return typeof height === "number" && Number.isFinite(height) && height > 0 ? height : null;
}

/** A document built for a view: from what HTML, the address a frame loads it from, and whether it has. */
export interface BuiltView {
    html: string;
    address: string;
    loaded: boolean;
}

/**
 * A view's frames once a document was built for it: the first is shown at once; a later one
 * loads beside the one shown, in place of one that still loads, until it can take its place.
 * The address names the document, so one built again the same, as when the theme is named
 * instead of followed or the HTML goes back to what is shown, leaves the frame shown as it is,
 * with what the user did in it, and nothing loading.
 */
export function withBuilt(frames: BuiltView[], built: BuiltView): BuiltView[] {
    const [shown, pending] = frames;
    if (shown === undefined) {
        return [built];
    }
    if (shown.address === built.address) {
        return [shown];
    }
    return pending?.address === built.address ? frames : [shown, built];
}

/**
 * A view's frames once the one at `address` has loaded: the one loading takes the shown one's
 * place; the one shown is marked loaded. One no longer there, replaced while it loaded, changes
 * nothing.
 */
export function afterLoad(frames: BuiltView[], address: string): BuiltView[] {
    const [shown, pending] = frames;
    if (pending?.address === address) {
        return [{ ...pending, loaded: true }];
    }
    return shown?.address === address && !shown.loaded ? [{ ...shown, loaded: true }] : frames;
}

/** Whether a frame loads `view`, as the host names a document it has, from `address`. */
export function loadedFrom(address: string, view: string): boolean {
    return address.endsWith(`/${view}`);
}

/**
 * A view's frames once the document of `view` did not come: without the frame that was to load it,
 * as that has nothing in it, or an earlier document's place that this one took.
 */
export function withoutFailed(frames: BuiltView[], view: string): BuiltView[] {
    const left = frames.filter(({ address }) => !loadedFrom(address, view));
    return left.length === frames.length ? frames : left;
}

/**
 * Whether data sent to a view now is posted to the frame shown: only once it has loaded, as it
 * is handed the data when it does, and only while it shows the HTML the data came for. Data
 * that came with new HTML goes to the new document as it loads.
 */
export function dataGoesToShown(shown: BuiltView | undefined, html: string): boolean {
    return shown?.loaded === true && shown.html === html;
}

/**
 * What a view's head says: the words given for it, or whose view it is, with the heading the
 * agent gave it after them. The agent's words never stand alone: they could pass for the app's.
 */
export function viewHeading(
    label: string | undefined,
    title: string | null,
    agent: string,
): string {
    if (label !== undefined) {
        return label;
    }
    return title === null
        ? `View from the ${agent}, sandboxed`
        : `View from the ${agent}: ${title}`;
}
