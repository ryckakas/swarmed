import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { AgentEvent } from "../api/types";
import { useStore } from "../store";
import { Transcript } from "./Transcript";

const LONG = "First line.\nSecond line.\nThird line.\nFourth line, folded away.";
const FROM_PEER = `Message from session 4 ("Tests"), another agent session of the same user:\n\n${LONG}`;

const EVENTS: AgentEvent[] = [
    { type: "user_message", text: LONG },
    { type: "text", text: "On it." },
    { type: "user_message", text: FROM_PEER },
    { type: "user_message", text: "Typed on the phone.", remote: true },
];

/**
 * The transcript of session 7 as it is first drawn, with the messages `open` shown whole. A
 * store drawn on the server is its initial state, whatever was set since, so that is where they
 * go, for this one drawing.
 */
function drawn(open: Record<string, number[]> = {}): string {
    const initial = useStore.getInitialState();
    const before = initial.openMessages;
    initial.openMessages = open;
    try {
        return renderToStaticMarkup(
            createElement(Transcript, {
                sessionId: 7,
                place: "7",
                events: EVENTS,
                working: false,
                sendsToBackground: false,
            }),
        );
    } finally {
        initial.openMessages = before;
    }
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

    it("keeps its ways on from it, folded or open", () => {
        expect(item(drawn(), 0)).toContain("said-actions");
        expect(item(drawn({ "7": [0] }), 0)).toContain("said-actions");
    });

    it("folded, offers nothing until it is drawn and found to leave some out", () => {
        expect(item(drawn(), 0)).not.toContain('class="said-more"');
    });

    it("opened, shows whole with a way to fold it again that says it is open", () => {
        const peer = item(drawn({ "7": [2] }), 2);
        expect(peer).toContain('data-folded="false"');
        const controls = /aria-controls="([^"]+)"/.exec(peer)?.[1];
        expect(controls).toBeDefined();
        expect(peer).toContain(`id="${controls}"`);
        expect(peer).toContain('aria-expanded="true"');
        expect(peer).toContain("Show less");
    });

    it("opened, opens no other, and only in its own transcript", () => {
        const html = drawn({ "7": [2] });
        for (const key of [0, 3]) {
            expect(item(html, key)).toContain('data-folded="true"');
        }
        // The same key in a sub-agent's transcript is another message.
        expect(item(drawn({ "7/toolu_01": [2] }), 2)).toContain('data-folded="true"');
    });
});
