import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commentKey, type ReviewComment } from "../review";
import { DiffLines } from "./DiffRows";

// No page is there to type into, so what the parts hand to React is noted as they are drawn.
const parts: { tag: unknown; does: Record<string, ((event: unknown) => void) | undefined> }[] = [];
vi.mock("react/jsx-dev-runtime", async (original) => {
    const runtime = await original<{ jsxDEV: (...given: unknown[]) => unknown }>();
    return {
        ...runtime,
        jsxDEV: (tag: unknown, does: never, ...more: unknown[]) => {
            parts.push({ tag, does });
            return runtime.jsxDEV(tag, does, ...more);
        },
    };
});

const TEXT = ["@@ -1,2 +1,2 @@", " const a = 1;", "-const b = 2;", "+const b = 3;", ""].join("\n");
const LINE = { path: "a.ts", line: 2, side: "new" } as const;

const onComment = vi.fn<(comment: ReviewComment) => void>();
const onWriting = vi.fn();

interface Shown {
    writing?: boolean;
    ignored?: boolean;
    newer?: boolean;
}

/** The diff with the box open on its second line, or not, holding `comments`. */
function diffWith(
    comments: ReviewComment[],
    { writing = true, ignored = false, newer }: Shown = {},
): string {
    parts.length = 0;
    return renderToStaticMarkup(
        createElement(DiffLines, {
            text: TEXT,
            path: "a.ts",
            comments,
            onComment,
            writing: writing ? commentKey(LINE) : null,
            onWriting,
            ignored,
            ...(newer !== undefined && { newer }),
        }),
    );
}

/** What the only `tag` drawn does `on` something. */
function does(tag: string, on: string, event: unknown) {
    const act = parts.find((part) => part.tag === tag)?.does[on];
    if (act === undefined) {
        throw new Error(`no ${tag} that does anything ${on}`);
    }
    act(event);
}
const type = (value: string) => does("textarea", "onChange", { target: { value } });

describe("the box a comment is written in", () => {
    beforeEach(() => {
        onComment.mockClear();
        onWriting.mockClear();
    });

    it("has what is typed be the comment from the first letter, and none once it is emptied", () => {
        diffWith([]);
        type("W");
        const comment = { ...LINE, code: "const b = 3;", text: "W" };
        expect(onComment).toHaveBeenLastCalledWith(comment);
        diffWith([comment]);
        type("");
        expect(onComment).toHaveBeenLastCalledWith({ ...comment, text: "" });
        // Neither closes the box.
        expect(onWriting).not.toHaveBeenCalled();
    });

    it("shows the comment there is, and only closes with Done", () => {
        const html = diffWith([{ ...LINE, code: "const b = 3;", text: "Why 3?" }]);
        expect(html).toContain(">Why 3?</textarea>");
        expect(html).toContain(">Done</button>");
        does("form", "onSubmit", { preventDefault: () => undefined });
        expect(onWriting).toHaveBeenCalledExactlyOnceWith(null);
        expect(onComment).not.toHaveBeenCalled();
    });

    it("closes with ⌘↩, and leaves ⌘⌫ to the text", () => {
        diffWith([]);
        const preventDefault = vi.fn();
        does("textarea", "onKeyDown", { key: "Backspace", metaKey: true, preventDefault });
        expect(onWriting).not.toHaveBeenCalled();
        expect(preventDefault).not.toHaveBeenCalled();
        does("textarea", "onKeyDown", { key: "Enter", metaKey: true, preventDefault });
        expect(onWriting).toHaveBeenCalledExactlyOnceWith(null);
        expect(preventDefault).toHaveBeenCalledTimes(1);
    });

    it("says that its lines may have changed since in a line of its own, there from the start", () => {
        const line = "diff-comment-newer";
        expect(diffWith([], { newer: false })).toContain(`<p class="${line}" role="status"></p>`);
        expect(diffWith([], { newer: true })).toMatch(new RegExp(`${line}[^>]*>Changed since`));
        // A pull request's review holds nothing, and has no such line.
        expect(diffWith([])).not.toContain(line);
        expect(diffWith([], { writing: false, newer: true })).not.toContain(line);
    });

    it("draws no other line again to say so", () => {
        /** What each line is drawn by, but for what it does, which this drawing makes anew. */
        const rows = (newer: boolean) => {
            diffWith([], { newer });
            return parts
                .filter(({ does: given }) => given.line !== undefined)
                .map(({ does: given }) => JSON.stringify(given));
        };
        const [was, is] = [rows(false), rows(true)];
        expect(is).toHaveLength(4);
        expect(is.filter((row, at) => row !== was[at])).toHaveLength(1);
    });

    it("is not there for a comment made on other code at the same place", () => {
        const other = [{ ...LINE, code: "const b = 9;", text: "Not this line." }];
        expect(diffWith(other)).not.toContain("Not this line.");
        expect(diffWith(other, { writing: false })).not.toContain("Not this line.");
    });

    it("holds the comment made on the line's code, of two at one number", () => {
        const here = { ...LINE, code: "const b = 3;", text: "This line." };
        const before = { ...LINE, code: "const b = 9;", text: "Not this line." };
        for (const both of [
            [here, before],
            [before, here],
        ]) {
            for (const writing of [true, false]) {
                const html = diffWith(both, { writing });
                expect(html).toContain("This line.");
                expect(html).not.toContain("Not this line.");
            }
            diffWith(both);
            type("");
            expect(onComment).toHaveBeenLastCalledWith({ ...here, text: "" });
        }
    });

    it("sends no line of a file git ignores, and says so above the lines", () => {
        const html = diffWith([], { ignored: true });
        const note = "Git ignores this file: a comment on it goes to the agent without its line.";
        expect(html.indexOf(note)).toBeLessThan(html.indexOf("const a"));
        expect(html).toContain(note);
        expect(diffWith([])).not.toContain(note);
        diffWith([], { ignored: true });
        type("Rotate it.");
        expect(onComment.mock.lastCall?.[0]).toMatchObject({ text: "Rotate it.", unquoted: true });
    });
});
