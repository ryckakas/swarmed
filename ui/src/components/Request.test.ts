import { createElement, type DependencyList, type EffectCallback } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useLostMessages } from "../lostMessages";
import type { RequestItem } from "../pending";
import { Request } from "./Request";
import { Touch } from "./touch";

/** What each layout effect of what is drawn runs again for, the outermost part's first. */
const again: (DependencyList | undefined)[] = [];

vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    useLayoutEffect: (_effect: EffectCallback, on?: DependencyList) => void again.push(on),
}));

const SESSION = 2;
const ITEM = {
    kind: "permission",
    requestId: "r",
    toolName: "Bash",
    input: { command: "ls" },
    description: null,
} as unknown as RequestItem;

const lost = useLostMessages.getInitialState();

/** What has a docked request take no press for a moment, while the box says `known` of a message. */
function startsAnewOn(known: "asked" | "unsure" | "there" | "missing" | null) {
    Object.assign(lost, { [SESSION]: known === null ? undefined : [{ known }] });
    again.length = 0;
    const request = createElement(Request, { item: ITEM, sessionId: SESSION });
    renderToStaticMarkup(createElement(Touch, { value: true }, request));
    return again[0];
}

afterEach(() => {
    Object.assign(lost, { [SESSION]: undefined });
});

describe("the first moment of a docked request", () => {
    it("begins again whenever what the message box says of a lost message changes", () => {
        const before = startsAnewOn(null);
        expect(before).toBeDefined();
        const asked = startsAnewOn("asked");
        expect(startsAnewOn("asked")).toEqual(asked);
        // The note comes, goes, or gives way to another: each time the box under it is as high as
        // it was no longer.
        for (const next of [null, "missing", "there", "unsure"] as const) {
            expect(startsAnewOn(next)).not.toEqual(asked);
        }
    });
});
