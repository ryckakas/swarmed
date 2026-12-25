import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { sampleProjects } from "../api/mock";
import { useStore } from "../store";
import { NextStrip } from "./NextStrip";

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };

/** The sample's one session that asks for something, and another. */
const ASKS = 1;
const OTHER = 2;

const drawn = (sessionId: number) => renderToStaticMarkup(createElement(NextStrip, { sessionId }));

describe("NextStrip", () => {
    beforeEach(() => {
        initial.projects = sampleProjects();
        initial.snoozeNow = Date.now();
    });
    afterEach(() => {
        Object.assign(initial, before);
    });

    it("names the next session that waits, says that it does, and how many", () => {
        const html = drawn(OTHER);
        expect(html).toContain("Next: Fix the redirect loop after login");
        expect(html).toContain("Needs you");
        expect(html).toContain("1 waiting");
    });

    it("takes no press at once, as it comes by itself close to the buttons of a request", () => {
        expect(drawn(OTHER)).toMatch(/class="request-safe"><button/);
    });

    it("has nothing to press where no other waits, and keeps its place to be told", () => {
        expect(drawn(ASKS)).toBe('<div class="phone-next-room" role="status"></div>');
    });
});
