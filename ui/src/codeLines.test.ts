import { describe, expect, it } from "vitest";
import { codeLines, commentsByLine, languageOf, lineComment, MAX_COLOURED } from "./codeLines";
import { type ReviewComment, reviewMessage } from "./review";

describe("languageOf", () => {
    it("tells the language by the extension, in any case", () => {
        expect(languageOf("src/main.rs")).toBe("rs");
        expect(languageOf("ui/src/App.tsx")).toBe("tsx");
        expect(languageOf("Cargo.toml")).toBe("toml");
        expect(languageOf("public/icons/check.SVG")).toBe("svg");
    });

    it("tells some files by their whole name", () => {
        expect(languageOf("Makefile")).toBe("makefile");
        expect(languageOf("app/Gemfile")).toBe("ruby");
    });

    it("guesses nothing for a name it does not know", () => {
        // The common languages have no grammar for it: plain, never another's colours.
        expect(languageOf("Dockerfile")).toBeNull();
        expect(languageOf("notes.unknown")).toBeNull();
        expect(languageOf(".env")).toBeNull();
        expect(languageOf("trailing.")).toBeNull();
        expect(languageOf("x.constructor")).toBeNull();
    });
});

/** The classes each run of a line is coloured with, by its text. */
function coloursOf(line: { parts: { text: string; classes: readonly string[] }[] } | undefined) {
    return line?.parts.map((part) => [part.text, part.classes.join(" ")]);
}

describe("codeLines", () => {
    it("keeps a block comment's colour on each of its lines", () => {
        const lines = codeLines("/* one\n   two\n   three */\nconst x = 1;\n", "ts");
        expect(lines.map((line) => line.text)).toEqual([
            "/* one",
            "   two",
            "   three */",
            "const x = 1;",
        ]);
        for (const line of lines.slice(0, 3)) {
            expect(line.parts.map((part) => part.classes)).toEqual([["hljs-comment"]]);
        }
        expect(coloursOf(lines[3])).toEqual([
            ["const", "hljs-keyword"],
            [" x = ", ""],
            ["1", "hljs-number"],
            [";", ""],
        ]);
    });

    it("keeps the spans a run is inside, outermost first", () => {
        const [line] = codeLines("fn go(name: &str) {}", "rs");
        const typed = line?.parts.find((part) => part.text === "str");
        expect(typed?.classes.at(-1)).toBe("hljs-type");
    });

    it("adds no line for a final line break, and keeps empty lines", () => {
        expect(codeLines("a\n\nb\n", null).map((line) => line.text)).toEqual(["a", "", "b"]);
        expect(codeLines("a\nb", null).map((line) => line.text)).toEqual(["a", "b"]);
        expect(codeLines("\n", null).map((line) => line.text)).toEqual([""]);
        expect(codeLines("", "ts")).toEqual([]);
    });

    it("drops the carriage return of Windows' line breaks", () => {
        const lines = codeLines("// one\r\nlet two = 2;\r\n", "ts");
        expect(lines.map((line) => line.text)).toEqual(["// one", "let two = 2;"]);
    });

    it("is plain without a language, with one it lacks, and past its length", () => {
        const plain = [{ text: "let x = 1;", classes: [] }];
        expect(codeLines("let x = 1;", null)[0]?.parts).toEqual(plain);
        expect(codeLines("let x = 1;", "no-such-language")[0]?.parts).toEqual(plain);
        const long = `let x = 1;\n${"y".repeat(MAX_COLOURED)}`;
        expect(codeLines(long, "ts")[0]?.parts).toEqual(plain);
    });
});

const comment = (line: number, code: string, more: Partial<ReviewComment> = {}) => ({
    path: "src/a.ts",
    line,
    side: "new" as const,
    code,
    text: `about ${line}`,
    ...more,
});

describe("commentsByLine", () => {
    const lines = codeLines("one\ntwo\nthree\n", null);

    it("places this file's comments on the lines they were made on", () => {
        const placed = commentsByLine([comment(2, "two"), comment(3, "three")], "src/a.ts", lines);
        expect([...placed.keys()]).toEqual([2, 3]);
        expect(placed.get(2)?.text).toBe("about 2");
    });

    it("leaves out a comment whose line no longer reads as it did", () => {
        expect(commentsByLine([comment(2, "zwei")], "src/a.ts", lines).size).toBe(0);
        expect(commentsByLine([comment(9, "nine")], "src/a.ts", lines).size).toBe(0);
    });

    it("places the one made on the line's code, of two at one number", () => {
        const here = comment(2, "two");
        const before = comment(2, "zwei", { text: "about what stood here" });
        for (const both of [
            [here, before],
            [before, here],
        ]) {
            expect([...commentsByLine(both, "src/a.ts", lines)]).toEqual([[2, here]]);
        }
    });

    it("leaves out another file's comments and those on removed lines", () => {
        const others = [
            comment(1, "one", { path: "src/b.ts" }),
            comment(1, "one", { side: "old" }),
        ];
        expect(commentsByLine(others, "src/a.ts", lines).size).toBe(0);
    });
});

describe("lineComment", () => {
    const lines = codeLines("PORT=3000\nDATABASE_URL=postgres://db.local\n", null);

    it("holds the line it is on, as it reads now", () => {
        const made = lineComment("config/app.env", 2, lines, "Use the test database.", false);
        expect(made).toEqual({
            path: "config/app.env",
            line: 2,
            side: "new",
            code: "DATABASE_URL=postgres://db.local",
            text: "Use the test database.",
        });
        expect(reviewMessage([made])).toContain("> DATABASE_URL=postgres://db.local");
    });

    it("never sends a line of a file git ignores", () => {
        const made = lineComment(".env", 2, lines, "Use the test database.", true);
        // Still placed on its line in the window.
        expect(commentsByLine([made], ".env", lines).get(2)).toBe(made);
        const message = reviewMessage([made]);
        expect(message).toContain(".env:2 (its text left out: git ignores this file)");
        expect(message).not.toContain("postgres");
    });
});
