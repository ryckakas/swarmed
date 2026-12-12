import type { ExportFormat, ExportParts } from "./api/types";

/** The ending a file of each format is saved with: the one the save dialog offers. */
export const EXPORT_ENDING: Record<ExportFormat, string> = {
    markdown: ".md",
    html: ".html",
};

/** What an export puts in beside what was said, as it starts: nothing until asked. */
export const NO_PARTS: ExportParts = {
    thinking: false,
    tools: false,
    results: false,
    terminal: false,
    images: false,
};

/** One choice the export dialog offers, with what it means said under it where it needs saying. */
export interface ExportChoice<T> {
    value: T;
    label: string;
    hint?: string;
}

/** The formats offered, Markdown first, as it is the default. */
export const EXPORT_FORMATS: readonly ExportChoice<ExportFormat>[] = [
    {
        value: "markdown",
        label: "Markdown",
        hint: "Text with its formatting, for an editor, a wiki or a pull request.",
    },
    {
        value: "html",
        label: "HTML",
        hint: "One page that opens in any browser. Nothing in it runs or loads from the network.",
    },
];

/** The parts offered beside what was said, in the order the dialog lists them. */
export const EXPORT_PARTS: readonly ExportChoice<keyof ExportParts>[] = [
    { value: "thinking", label: "What the model thought" },
    {
        value: "tools",
        label: "Tool calls",
        hint: "Their inputs can hold secrets too: a file written, or a command with a token.",
    },
    {
        value: "results",
        label: "Tool results",
        hint: "They can hold anything a file or command showed, secrets in a .env included.",
    },
    {
        value: "terminal",
        label: "Terminal output sent to the agent",
        hint: "It can show secrets, as anything printed can.",
    },
    {
        value: "images",
        label: "Pasted images",
        hint: "Carried inside an HTML file; a Markdown file names where they are kept.",
    },
];

/** Characters a file name cannot hold on one system or another, apart from control characters. */
const UNFIT = '/\\:*?"<>|';

/** How many characters of the title the name keeps, well inside what any file system allows. */
const LONGEST = 100;

/**
 * The name a session's export is first offered under: its title, with each character a file
 * name cannot hold made a space, blank space run together, no dot at either end (one at the
 * start would hide the file), cut to `LONGEST` characters, or "conversation" for a title that
 * leaves nothing; then the format's ending.
 */
export function exportFileName(title: string, format: ExportFormat): string {
    const fit = [...title].map((character) => (fits(character) ? character : " ")).join("");
    const kept = [...bare(fit.replace(/\s+/g, " "))].slice(0, LONGEST).join("");
    return `${bare(kept) || "conversation"}${EXPORT_ENDING[format]}`;
}

/** Whether a file name can hold the character: no control character and none of `UNFIT`. */
function fits(character: string): boolean {
    const code = character.codePointAt(0) ?? 0;
    const control = code < 0x20 || (code >= 0x7f && code <= 0x9f);
    return !(control || UNFIT.includes(character));
}

/** The text without blank space or dots at either end. */
function bare(text: string): string {
    return text.replace(/^[\s.]+|[\s.]+$/g, "");
}
