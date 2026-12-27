import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { MathShown } from "../api/types";
import { AgentMarkdown, UntrustedMarkdown } from "./Markdown";

const TABLE = [
    "| Task | What it does |",
    "| --- | --- |",
    "| `own-links` | Lets a rule name the rules it builds on. |",
].join("\n");

/**
 * Where a table starts: in the box that scrolls it sideways, as a table still, which is named
 * and a stop for the keyboard, so that the keyboard can scroll it.
 */
const BOXED = '<section class="prose-table" aria-label="Table" tabindex="0"><table>';

describe("a table", () => {
    it("is in a box of its own in a reply, whatever the settings", () => {
        const settings: [MathShown, boolean][] = [
            ["off", false],
            ["off", true],
            ["standard", false],
            ["standard", true],
        ];
        for (const [math, views] of settings) {
            const drawn = renderToStaticMarkup(
                createElement(AgentMarkdown, { text: TABLE, math, views }),
            );
            expect(drawn).toContain(BOXED);
            expect(drawn).toContain("<th>Task</th>");
        }
    });

    it("is in a box of its own in an issue", () => {
        const drawn = renderToStaticMarkup(createElement(UntrustedMarkdown, { text: TABLE }));
        expect(drawn).toContain(BOXED);
    });

    it("leaves the rest of the text as it was", () => {
        const drawn = renderToStaticMarkup(
            createElement(AgentMarkdown, { text: "No table here.", math: "off", views: false }),
        );
        expect(drawn).toBe("<p>No table here.</p>");
    });
});

/** The copy button, as each code block has it. */
const COPY = 'aria-label="Copy code"';

/** How many times `part` stands in `drawn`. */
function count(drawn: string, part: string): number {
    return drawn.split(part).length - 1;
}

/** Where a code block starts: under its caption, with the button, then named and a stop. */
const BLOCK = '<figure class="code-block"><figcaption class="code-caption">';

/** A block's code, named by its language where it names one, and a stop for the keyboard. */
const CODE_REGION = '<pre class="code-pre" role="region" aria-label="Code, sh" tabindex="0">';

describe("a code block", () => {
    const CODE = "Run:\n\n```sh\ncargo test\n```\n\nThen:\n\n    cargo fmt\n";

    it("has a copy button in a reply, whatever the settings", () => {
        const settings: [MathShown, boolean][] = [
            ["off", false],
            ["off", true],
            ["standard", false],
            ["standard", true],
        ];
        for (const [math, views] of settings) {
            const drawn = renderToStaticMarkup(
                createElement(AgentMarkdown, { text: CODE, math, views }),
            );
            expect(count(drawn, COPY)).toBe(2);
            expect(drawn).toContain(BLOCK);
            expect(drawn).toContain(CODE_REGION);
        }
    });

    it("names its language in its caption, and none where it names none", () => {
        const drawn = renderToStaticMarkup(
            createElement(AgentMarkdown, { text: CODE, math: "off", views: false }),
        );
        expect(drawn).toContain('<span class="code-language">sh</span>');
        expect(drawn).toContain('<span class="code-language"></span>');
    });

    it("has a copy button in an issue", () => {
        const drawn = renderToStaticMarkup(createElement(UntrustedMarkdown, { text: CODE }));
        expect(count(drawn, COPY)).toBe(2);
    });

    it("has a copy button in a <pre> written as HTML in an issue", () => {
        const drawn = renderToStaticMarkup(
            createElement(UntrustedMarkdown, { text: "<pre>make all</pre>" }),
        );
        expect(count(drawn, COPY)).toBe(1);
    });

    it("has none where it is shown as a view", () => {
        const view = "```html-view\n<p>Hello</p>\n```";
        const drawn = renderToStaticMarkup(
            createElement(AgentMarkdown, { text: view, math: "off", views: true }),
        );
        expect(drawn).not.toContain(COPY);
        expect(drawn).not.toContain("<pre");
    });

    it("has one when a view's block stays code", () => {
        const view = "```html-view\n<p>Hello</p>\n```";
        const off = renderToStaticMarkup(
            createElement(AgentMarkdown, { text: view, math: "off", views: false }),
        );
        const issue = renderToStaticMarkup(createElement(UntrustedMarkdown, { text: view }));
        expect(count(off, COPY)).toBe(1);
        expect(count(issue, COPY)).toBe(1);
    });

    it("of HTML has both the copy button and the offer to show it as a view", () => {
        const html = "```html\n<p>Hello</p>\n```";
        const drawn = renderToStaticMarkup(
            createElement(AgentMarkdown, { text: html, math: "off", views: true }),
        );
        expect(drawn).toContain("Show as a view");
        expect(count(drawn, COPY)).toBe(1);
    });

    it("leaves code in a line alone", () => {
        const drawn = renderToStaticMarkup(
            createElement(AgentMarkdown, { text: "Run `ls` now.", math: "off", views: false }),
        );
        expect(drawn).not.toContain(COPY);
    });
});

describe("a numbered list", () => {
    const listed = (text: string) =>
        renderToStaticMarkup(createElement(AgentMarkdown, { text, math: "off", views: false }));

    it("has room for its widest number, however far it counts", () => {
        expect(listed("1. one\n2. two")).toContain("--marker-digits:1");
        expect(listed("19. a\n20. b\n21. c")).toContain("--marker-digits:2");
        expect(listed("99. a\n100. b")).toContain("--marker-digits:3");
    });

    it("keeps the number it starts from", () => {
        expect(listed("19. a\n20. b")).toContain('start="19"');
    });
});

describe("a link, meta or base element written in a reply", () => {
    const written = (tag: string) =>
        `<${tag} rel="icon" href="https://example.com/a" content="https://example.com/a">`;
    const settings: [MathShown, boolean][] = [
        ["off", false],
        ["off", true],
        ["standard", false],
        ["standard", true],
    ];

    it.each(settings)("is text and no element, with math %s and views %s", (math, views) => {
        for (const tag of ["link", "LINK", "meta", "META", "base", "BASE"]) {
            const text = [
                "First words.",
                "",
                written(tag),
                "",
                `Before ${written(tag)} after.`,
                "",
                `<details><summary>Logs</summary>${written(tag)}Folded</details>`,
                "",
                "Last words.",
            ].join("\n");
            const drawn = renderToStaticMarkup(createElement(AgentMarkdown, { text, math, views }));
            // In all that is drawn: React may move such an element to the front of it.
            expect(drawn).not.toMatch(/<\/?(link|meta|base)\b/i);
            // Nor is its address in any other element's tag.
            expect(drawn).not.toMatch(/<[^>]*example\.com/);
            expect(count(drawn, `&lt;${tag} rel=`)).toBe(3);
            expect(drawn).toContain("<p>First words.</p>");
            expect(drawn).toContain("<p>Last words.</p>");
        }
    });
});
