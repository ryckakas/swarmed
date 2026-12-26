import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LINK_UP } from "../api/client";
import { sampleProjects } from "../api/mock";
import type { FileDiff, Session } from "../api/types";
import { HostAway } from "../components/NeedsHost";
import { Touch } from "../components/touch";
import { drawnWords } from "../drawnWords";
import type { ReviewComment } from "../review";
import { CONVERSATION_SHOWN, type FileShown, useStore } from "../store";
import type { DiffRead, Source } from "../useChanges";
import { FilePage } from "./FilePage";
import type { Picked } from "./picked";

vi.mock("./useFocusBack", () => ({ useFocusBack: () => undefined }));

// What is read of the file is there as it is drawn, `first` before it for the diff read at first.
const reads = vi.hoisted(() => ({
    first: [] as object[],
    said: null as object | string | null,
}));
vi.mock("../useKeptRead", async (original) => ({
    ...(await original<typeof import("../useKeptRead")>()),
    useKeptRead: () => reads.first.shift() ?? reads.said,
}));

// No page is there to press or type in, so what the parts hand to React is noted as they are drawn.
type Does = Record<string, unknown>;
const parts: { tag: unknown; does: Does }[] = [];
vi.mock("react/jsx-dev-runtime", async (original) => {
    const runtime = await original<{ jsxDEV: (...given: unknown[]) => unknown }>();
    return {
        ...runtime,
        jsxDEV: (tag: unknown, does: Does, ...more: unknown[]) => {
            parts.push({ tag, does });
            return runtime.jsxDEV(tag, does, ...more);
        },
    };
});

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };

const TASK = 1;
const SESSION = 1;
const PATH = "src/auth/login.ts";
const WHOLE: Source = { kind: "task", project: "storefront", task: "fix-login-redirect" };
const TEXT = [
    "@@ -1,2 +1,2 @@ login()",
    " const a = 1;",
    "-const b = 2;",
    "+const b = 3;",
    "\\ No newline at end of file",
].join("\n");
const ADDED: Picked = { line: 2, side: "new", code: "const b = 3;" };

const read = (change: Partial<FileDiff> = {}): DiffRead => ({
    version: 0,
    diff: { text: TEXT, truncated: false, ignored: false, ...change },
});
const saidOn = (picked: Picked, text: string): ReviewComment => ({ path: PATH, ...picked, text });

/** The sample's session that asks for something, changed as `change` says. */
function session(change: Partial<Session> = {}): Session {
    const all = sampleProjects().flatMap(({ tasks }) => tasks.flatMap(({ sessions }) => sessions));
    const found = all.find(({ id }) => id === SESSION);
    if (found === undefined) {
        throw new Error("the sample has no such session");
    }
    return { ...found, ...change };
}

interface Drawn {
    at?: Picked | null;
    comments?: ReviewComment[];
    of?: Session;
    /** Whether the Mac cannot be reached. */
    away?: boolean;
    source?: Source;
}

/** The file open over the session's conversation, with the line `at` picked. */
function page(drawing: Drawn = {}): string {
    const { at = null, comments = [], of = session(), away = false, source = WHOLE } = drawing;
    const file: FileShown = { taskId: TASK, source, path: PATH, at };
    const shown = {
        phoneShows: { [SESSION]: { ...CONVERSATION_SHOWN, file } },
        reviews: { [TASK]: comments },
        link: away ? { up: false, kind: "silent" as const, since: 1, trying: false } : LINK_UP,
    };
    Object.assign(initial, shown);
    useStore.setState(shown);
    parts.length = 0;
    const drawn = createElement(FilePage, { session: of, file });
    return renderToStaticMarkup(
        createElement(Touch, { value: true }, createElement(HostAway, { value: away }, drawn)),
    );
}

/** The one part drawn as `tag` that `is` the one meant. */
function part(tag: string, is: (does: Does) => boolean = () => true): Does {
    const found = parts.filter((one) => one.tag === tag && is(one.does)).at(-1);
    if (found === undefined) {
        throw new Error(`no such ${tag}`);
    }
    return found.does;
}
const button = (label: string) => part("button", ({ children }) => children === label);
const call = (does: Does, on: string, event?: unknown) =>
    (does[on] as (event: unknown) => void)(event);
const type = (value: string) => call(part("textarea"), "onChange", { target: { value } });

const fileNow = () => useStore.getState().phoneShows[SESSION]?.file;
const reviewNow = () => useStore.getState().reviews[TASK];

/** Each line of code drawn, by what it says, and whether it is picked and commented on. */
function lines(html: string) {
    const drawn = /<button[^>]*class="phone-file-line[^>]*>.*?<\/button>/gs;
    return Array.from(html.matchAll(drawn), ([line]) => ({
        says: drawnWords(line),
        picked: line.includes('aria-pressed="true"'),
        commented: line.includes('data-commented="true"'),
    }));
}

beforeEach(() => {
    initial.projects = sampleProjects();
    reads.said = read();
});
afterEach(() => {
    Object.assign(initial, before);
});

describe("a file open over the conversation", () => {
    it("names itself and draws each line of code as one button, and nothing else as one", () => {
        const html = page();
        expect(html).toContain("<h1>login.ts</h1>");
        expect(html).toContain("<bdi>src/auth/</bdi>");
        expect(lines(html).map(({ says }) => says)).toEqual([
            "1 const a = 1;",
            "2−const b = 2;",
            "2+const b = 3;",
        ]);
        expect(html).toContain(">login()</p>");
        expect(html).toContain(">No newline at end of file</p>");
        expect(html).toContain("Tap a line in a file to comment on it.");
    });

    it("has the way back close it alone", () => {
        page();
        call(
            part("button", (does) => does["aria-label"] === "Close the file"),
            "onClick",
        );
        expect(useStore.getState().phoneShows[SESSION]).toEqual(CONVERSATION_SHOWN);
    });

    it("says what it has instead of lines", () => {
        const said = (of: object | string | null) => {
            reads.said = of;
            return page();
        };
        expect(said(null)).toContain("Reading the diff…");
        expect(said("Error: No diff.")).toContain("Error: No diff.");
        expect(said(read({ truncated: true }))).toContain("The diff is longer; the rest is not");
        expect(said(read({ text: "" }))).toContain("Nothing is changed in this file any more.");
        const binary = "diff --git a/x b/x\nBinary files a/x and b/x differ";
        expect(said(read({ text: binary }))).toContain("Binary files a/x and b/x differ");
        const mode = "diff --git a/x b/x\nold mode 100644\nnew mode 100755";
        expect(said(read({ text: mode }))).toContain("This change has no lines to show.");
        expect(said(read())).not.toContain("Git ignores this file");
        expect(said(read({ ignored: true }))).toContain("Git ignores this file");
    });

    it("says of a turn that it changed nothing in the file, which it may never have", () => {
        reads.said = read({ text: "" });
        const html = page({ source: { kind: "turn", session: SESSION, message: 4 } });
        expect(html).toContain("This turn changed nothing in this file.");
        expect(html).not.toContain("any more");
        expect(page()).not.toContain("This turn");
    });

    it("offers a newer diff, out of reach at first, and only while no line is picked", () => {
        const drawn = (at: Picked | null) => {
            reads.first = [read()];
            reads.said = { ...read({ text: `${TEXT}\n+more` }), version: 1 };
            return page({ at });
        };
        const OFFER = "Changed since. Show it now";
        const html = drawn(null);
        expect(html).toMatch(
            new RegExp(`role="status"><div class="request-safe"><button[^>]*>${OFFER}<`),
        );
        // What is shown stays meanwhile.
        expect(lines(html)).toHaveLength(3);
        expect(drawn(ADDED)).not.toContain(OFFER);
        expect(page()).not.toContain(OFFER);
    });

    it("says so where its task is gone, and stays until it is closed", () => {
        initial.projects = [];
        expect(page()).toContain("is no longer there.");
        expect(fileNow()).not.toBeNull();
    });
});

describe("a line picked", () => {
    it("is marked and named at the foot, and nothing takes the keyboard for it", () => {
        page();
        const row = part("button", (does) => String(does.className).includes("diff-added"));
        call(row, "onClick");
        expect(fileNow()?.at).toEqual(ADDED);
        const html = page({ at: ADDED });
        expect(lines(html).map(({ picked }) => picked)).toEqual([false, false, true]);
        expect(html).toContain("<strong>Line 2, added</strong> <code>const b = 3;</code>");
        expect(html).not.toMatch(/autofocus/i);
        expect(html).not.toContain("Tap a line in a file to comment on it.");
    });

    it("gives way to the line beside it until there are words, which never change their line", () => {
        page({ at: ADDED });
        expect(button("Line after").disabled).toBe(true);
        call(button("Line before"), "onClick");
        expect(fileNow()?.at).toEqual({ line: 2, side: "old", code: "const b = 2;" });
        page({ at: ADDED, comments: [saidOn(ADDED, "W")] });
        expect(button("Line before").disabled).toBe(true);
    });

    it("has its comment in the store from the first letter, and none once it is emptied", () => {
        page({ at: ADDED });
        type("W");
        expect(reviewNow()).toEqual([saidOn(ADDED, "W")]);
        page({ at: ADDED, comments: [saidOn(ADDED, "W")] });
        type("");
        expect(reviewNow()).toEqual([]);
        expect(fileNow()?.at).toEqual(ADDED);
    });

    it("keeps its comment as Done closes the panel, and the file open", () => {
        const comments = [saidOn(ADDED, "Why 3?")];
        expect(page({ at: ADDED, comments })).toContain(">Why 3?</textarea>");
        call(part("form"), "onSubmit", { preventDefault: () => undefined });
        expect(fileNow()).toMatchObject({ path: PATH, at: null });
        expect(reviewNow()).toEqual(comments);
    });

    it("never has the line of a file git ignores sent", () => {
        reads.said = read({ ignored: true });
        page({ at: ADDED });
        type("Rotate it.");
        expect(reviewNow()).toEqual([{ ...saidOn(ADDED, "Rotate it."), unquoted: true }]);
        // Nor before anything is known of the file.
        reads.said = null;
        page({ at: ADDED });
        type("Rotate it.");
        expect(reviewNow()?.[0]).toHaveProperty("unquoted", true);
    });

    it("keeps its words where the diff no longer has it, and says so", () => {
        const gone: Picked = { line: 9, side: "new", code: "const c = 4;" };
        const comments = [saidOn(gone, "Why 4?")];
        const html = page({ at: gone, comments });
        expect(html).toContain("<strong>Line 9</strong> <code>const c = 4;</code>");
        expect(html).toContain("This line is not in what is shown now.");
        expect(html).toContain(">Why 4?</textarea>");
        type("Why not 5?");
        expect(reviewNow()).toEqual([saidOn(gone, "Why not 5?")]);
        expect(page({ at: ADDED })).not.toContain("This line is not in");
    });

    it("keeps its words, to change and to drop, where there is no diff to show at all", () => {
        const comments = [saidOn(ADDED, "Why 3?")];
        for (const none of [null, "Error: No diff."]) {
            reads.said = none;
            const html = page({ at: ADDED, comments });
            expect(lines(html)).toEqual([]);
            expect(html).toContain("<strong>Line 2</strong> <code>const b = 3;</code>");
            expect(html).toContain(">Why 3?</textarea>");
            // Whether the line is still there is not known.
            expect(html).not.toContain("This line is not in");
            type("Why not 2?");
            expect(reviewNow()).toMatchObject([{ ...ADDED, text: "Why not 2?" }]);
            type("");
            expect(reviewNow()).toEqual([]);
        }
    });

    it("says of a comment on a turn that is not known why there is no diff, whatever was read", () => {
        const [first, ...others] = sampleProjects();
        if (first === undefined) {
            throw new Error("the sample has no project");
        }
        const group = { ...first, name: "shop", group: true, members: ["web", "api"], tasks: [] };
        initial.projects = [first, ...others, group];
        const source: Source = { kind: "task", project: "shop", task: "both" };
        const comments = [saidOn(ADDED, "Why 3?")];
        for (const said of ["Error: a group has none of its own", null, read()]) {
            reads.said = said;
            for (const away of [false, true]) {
                const html = page({ at: ADDED, comments, source, away });
                expect(html).toContain("Which turn this comment was made on is not known");
                expect(html).not.toMatch(/none of its own|changes-error|Reading the diff/);
                expect(lines(html)).toEqual([]);
                expect(html).toContain(">Why 3?</textarea>");
            }
        }
        // Where a repository's own diff cannot be read, the reason is what was told.
        reads.said = "Error: No diff.";
        expect(page({ at: ADDED, comments })).toContain("Error: No diff.");
    });

    it("says that the file may have changed since, in a line that is always there", () => {
        const note = '<p class="phone-comment-note" role="status">';
        expect(page({ at: ADDED })).toContain(`${note}</p>`);
        reads.said = { ...read(), version: -1 };
        expect(page({ at: ADDED })).toContain(`${note}Changed since? Read again after Done.`);
    });
});

describe("a commented line", () => {
    it("has a mark, and its words stand nowhere between the lines", () => {
        const html = page({ comments: [saidOn(ADDED, "Why 3?")] });
        expect(lines(html).map(({ commented }) => commented)).toEqual([false, false, true]);
        expect(html).not.toContain("Why 3?");
    });

    it("is not the one that reads otherwise at its place, as in a turn's own diff", () => {
        const html = page({ comments: [saidOn({ ...ADDED, code: "const b = 9;" }, "Why 9?")] });
        expect(lines(html).some(({ commented }) => commented)).toBe(false);
    });
});

describe("what the agent asks while a file is open", () => {
    const NEEDS = ">Needs you</button>";
    const ROOM = 'class="phone-file-needs-room" aria-hidden="true">Needs you</span>';

    it("is said at the end of its head exactly while the session waits, in room always held", () => {
        const waits = page();
        expect(waits).toContain(NEEDS);
        expect(waits).toContain(ROOM);
        expect(waits).toMatch(/role="status"><div class="request-safe"><button[^>]*>Needs you</);
        // An architect that has the request deals with it: the user is not needed.
        const others = [session({ status: "working" }), session({ waits_on: 7 })];
        for (const of of others) {
            const html = page({ of });
            expect(html).not.toContain(NEEDS);
            expect(html).toContain(ROOM);
            expect(html).toContain('<div role="status"></div>');
        }
    });

    it("closes the file as it is pressed, and keeps the comment half written", () => {
        const comments = [saidOn(ADDED, "Why")];
        page({ at: ADDED, comments });
        call(button("Needs you"), "onClick");
        expect(fileNow()).toBeNull();
        expect(reviewNow()).toEqual(comments);
    });
});

describe("a file while the Mac cannot be reached", () => {
    it("keeps what was read, and has the field on, and Send off", () => {
        const comments = [saidOn(ADDED, "Why 3?")];
        const writing = page({ at: ADDED, comments, away: true });
        expect(lines(writing)).toHaveLength(3);
        expect(writing).not.toMatch(/<fieldset[^>]*disabled/);
        expect(part("textarea")).not.toHaveProperty("disabled");
        expect(page({ comments, away: true })).toMatch(
            /<fieldset class="needs-host" disabled="">.*Send to the agent/s,
        );
    });
});
