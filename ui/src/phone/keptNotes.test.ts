import { createElement, type ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LINK_UP } from "../api/client";
import { sampleProjects } from "../api/mock";
import { HostAway } from "../components/NeedsHost";
import { Touch } from "../components/touch";
import { NOTHING_KEPT, photosGoneSaid, TOO_LONG, TOO_MUCH, useKept } from "../keptNotes";
import { NO_DRAFT } from "../sending";
import { useStore } from "../store";
import { findSession } from "../tree";
import { MessageBox } from "./MessageBox";
import { New } from "./New";
import { ReviewFoot } from "./ReviewFoot";

vi.mock("../api", async () => {
    const { createMockApi } = await import("../api/mock");
    return { api: createMockApi("?remote&app") };
});
vi.mock("react-dom", () => ({ createPortal: (children: ReactNode) => children }));

// A store drawn on the server is its initial state.
const [initial, kept] = [useStore.getInitialState(), useKept.getInitialState()];
const before = { ...initial };
const nothing = { ...NOTHING_KEPT };
const words = { ...NO_DRAFT, text: "half a thought" };
const COMMENT = { path: "a.ts", line: 3, side: "new" as const, code: "let x;", text: "Why?" };

const drawn = (node: ReactNode, away = false) =>
    renderToStaticMarkup(
        createElement(Touch, { value: true }, createElement(HostAway, { value: away }, node)),
    );
const times = (html: string, said: string) => html.split(said).length - 1;

beforeEach(() => {
    Object.assign(initial, { projects: sampleProjects(), load: "ready", link: LINK_UP });
    Object.assign(kept, { keeps: true });
});
afterEach(() => {
    Object.assign(initial, before);
    Object.assign(kept, nothing);
});

describe("what a message box says of what the phone keeps", () => {
    const box = () => {
        const session = findSession(initial.projects, 3);
        return session ? drawn(createElement(MessageBox, { session, asked: false })) : "";
    };

    it("is nothing for a text that is kept", () => {
        initial.drafts = { 3: words };
        expect(box()).not.toContain("phone-box-note");
    });

    it("is how many photos are gone, for as long as the box holds what came back", () => {
        initial.drafts = { 3: words };
        kept.photosGone = { "1/message/3": { draft: words, photos: 2 } };
        const said = "2 photos are gone, as only text is kept. Add them again.";
        expect(times(box(), said)).toBe(1);
        initial.drafts = { 3: { ...words, text: "half a thought more" } };
        expect(box()).not.toContain(said);
        initial.drafts = {};
        expect(box()).not.toContain(said);
        expect(photosGoneSaid(1)).toBe("The photo is gone, as only text is kept. Add it again.");
    });

    it("is that it is too long to be kept, of this session alone", () => {
        initial.drafts = { 3: words };
        kept.unkept = new Set(["1/message/4"]);
        expect(box()).not.toContain(TOO_LONG);
        kept.unkept = new Set(["1/message/3"]);
        expect(times(box(), TOO_LONG)).toBe(1);
    });
});

describe("what New says of what the phone keeps", () => {
    const note = (away = false) =>
        /<div class="phone-new-note" data-says="(\w+)"[^>]*><p>(.*?)<\/p>/.exec(
            drawn(createElement(New), away),
        );

    it("stands where it says what Start does, and moves nothing there", () => {
        Object.assign(initial, {
            phoneNew: { home: "storefront" },
            newTaskDrafts: { storefront: words },
        });
        expect(note()?.[1]).toBe("hint");
        kept.unkept = new Set(["1/new-task/storefront"]);
        expect(note()?.slice(1)).toEqual(["kept", TOO_LONG]);
        // What can be done now goes first.
        expect(note(true)?.[1]).toBe("away");
        initial.phoneNew = { home: "storefront", task: 1 };
        expect(note()?.[1]).toBe("hint");
        kept.unkept = new Set(["1/new-session/1"]);
        expect(note()?.[1]).toBe("kept");
    });
});

describe("what the foot under comments says of what the phone keeps", () => {
    const foot = (away = false) =>
        drawn(createElement(ReviewFoot, { sessionId: 1, taskId: 1, source: null }), away);

    it("has the room that is held for the longest it says", () => {
        initial.reviews = { 1: [COMMENT] };
        expect(foot()).not.toContain(TOO_MUCH);
        kept.unkept = new Set(["1/comments/1"]);
        expect(times(foot(), TOO_MUCH)).toBe(1);
        const [, held = ""] = /phone-review-room"[^>]*>([^<]*)</.exec(foot()) ?? [];
        expect(TOO_MUCH.length).toBeLessThan(held.length);
        expect(foot(true)).not.toContain(TOO_MUCH);
        initial.reviews = { 1: [{ ...COMMENT, maybeSent: true } as typeof COMMENT] };
        expect(foot()).not.toContain(TOO_MUCH);
    });
});
