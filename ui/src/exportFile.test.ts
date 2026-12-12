import { describe, expect, it } from "vitest";
import { EXPORT_FORMATS, EXPORT_PARTS, exportFileName, NO_PARTS } from "./exportFile";

describe("exportFileName", () => {
    it("is the title with the format's ending", () => {
        expect(exportFileName("Fix the redirect loop after login", "markdown")).toBe(
            "Fix the redirect loop after login.md",
        );
        expect(exportFileName("Fix the redirect loop after login", "html")).toBe(
            "Fix the redirect loop after login.html",
        );
    });

    it("makes each character a file name cannot hold a space, and runs blank space together", () => {
        expect(exportFileName('feat: ui/src <a|b> "x" *y* \\z', "markdown")).toBe(
            "feat ui src a b x y z.md",
        );
        expect(exportFileName("Why does the CSV export drop the VAT column?", "html")).toBe(
            "Why does the CSV export drop the VAT column.html",
        );
    });

    it("leaves no control character, a line break or a tab included", () => {
        expect(exportFileName("one\ntwo\tthree\u0000four\u007ffive\u0085six", "markdown")).toBe(
            "one two three four five six.md",
        );
    });

    it("leaves no dot at the start, which would hide the file, nor at the end", () => {
        expect(exportFileName(".env check", "markdown")).toBe("env check.md");
        expect(exportFileName("Fix the bug.", "markdown")).toBe("Fix the bug.md");
        expect(exportFileName("  ..  spaced out  ..  ", "html")).toBe("spaced out.html");
    });

    it("is 'conversation' for a title that leaves nothing", () => {
        expect(exportFileName("", "markdown")).toBe("conversation.md");
        expect(exportFileName("   ", "html")).toBe("conversation.html");
        expect(exportFileName("???///...", "markdown")).toBe("conversation.md");
    });

    it("keeps at most 100 characters of the title, by character, not by code unit", () => {
        const long = "🐝".repeat(150);
        const name = exportFileName(long, "markdown");
        expect([...name.replace(/\.md$/, "")]).toHaveLength(100);
        expect(name.endsWith("🐝.md")).toBe(true);
        // Cut where a space was, it ends on no blank space.
        expect(exportFileName(`${"a".repeat(99)} b`, "html")).toBe(`${"a".repeat(99)}.html`);
    });

    it("keeps letters of any script", () => {
        expect(exportFileName("Überprüfe die Rechnung – schnell", "markdown")).toBe(
            "Überprüfe die Rechnung – schnell.md",
        );
    });
});

describe("the export's choices", () => {
    it("offer Markdown first, the default", () => {
        expect(EXPORT_FORMATS.map((choice) => choice.value)).toEqual(["markdown", "html"]);
    });

    it("offer every part once, each off as the dialog opens", () => {
        expect(EXPORT_PARTS.map((choice) => choice.value).sort()).toEqual(
            Object.keys(NO_PARTS).sort(),
        );
        expect(Object.values(NO_PARTS).every((on) => !on)).toBe(true);
    });

    it("warn of secrets on every part that can hold them", () => {
        const warned = EXPORT_PARTS.filter((choice) => /secrets/.test(choice.hint ?? ""));
        expect(warned.map((choice) => choice.value)).toEqual(["tools", "results", "terminal"]);
    });
});
