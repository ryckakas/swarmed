import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { AgentEvent } from "../api/types";
import { FoldedWords } from "./MessageFold";
import { Transcript } from "./Transcript";

const LONG = "First line.\nSecond line.\nThird line.\nFourth line, folded away.";
const FROM_PEER = `Message from session 4 ("Tests"), another agent session of the same user:\n\n${LONG}`;

const EVENTS: AgentEvent[] = [
    { type: "user_message", text: LONG },
    { type: "text", text: "On it." },
    { type: "user_message", text: FROM_PEER },
    { type: "user_message", text: "Typed on the phone.", remote: true },
];

/** The transcript of session 7 as it is first drawn. */
function drawn(): string {
    return renderToStaticMarkup(
        createElement(Transcript, {
            sessionId: 7,
            place: "7",
            events: EVENTS,
            working: false,
            sendsToBackground: false,
        }),
    );
}

/** The `<li>` of the transcript's item `key`, as drawn. */
function item(html: string, key: number): string {
    const start = html.indexOf(`data-key="${key}"`);
    const end = html.indexOf("</li>", start);
    return html.slice(start, end);
}

describe("a posted message", () => {
    it("starts folded, the user's own and another session's alike", () => {
        const html = drawn();
        for (const key of [0, 2, 3]) {
            expect(item(html, key)).toContain('class="said-body" data-folded="true"');
        }
        // A reply is never folded.
        expect(item(html, 1)).not.toContain("said-body");
    });

    it("keeps where it came from above its folded words", () => {
        const html = drawn();
        const peer = item(html, 2);
        expect(peer.indexOf("Tests")).toBeLessThan(peer.indexOf("said-body"));
        const remote = item(html, 3);
        expect(remote.indexOf("Typed on claude.ai")).toBeLessThan(remote.indexOf("said-body"));
    });

    it("keeps all its words: the fold only draws them shorter", () => {
        const html = drawn();
        expect(item(html, 0)).toContain("Fourth line, folded away.");
        expect(item(html, 2)).toContain("Fourth line, folded away.");
    });

    it("keeps its ways on from it while folded", () => {
        expect(item(drawn(), 0)).toContain("said-actions");
    });
});

describe("a posted message's words", () => {
    const words = (open: boolean) =>
        renderToStaticMarkup(
            createElement(FoldedWords, { open, onToggle: () => {}, text: LONG }, LONG),
        );

    it("folded, offer nothing until they are drawn and found to leave some out", () => {
        const html = words(false);
        expect(html).toContain('data-folded="true"');
        expect(html).not.toContain("<button");
    });

    it("opened, show whole with a way to fold them again that says they are open", () => {
        const html = words(true);
        expect(html).toContain('data-folded="false"');
        const controls = /aria-controls="([^"]+)"/.exec(html)?.[1];
        expect(controls).toBeDefined();
        expect(html).toContain(`id="${controls}"`);
        expect(html).toContain('aria-expanded="true"');
        expect(html).toContain("Show less");
    });
});
