import { createElement, type DependencyList, type EffectCallback } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { LINK_UP, type LinkStanding } from "../api/client";
import { useLostMessages } from "../lostMessages";
import type { RequestItem } from "../pending";
import { typeOwn, unanswered } from "../questions";
import { useStore } from "../store";
import { Request } from "./Request";
import { Touch } from "./touch";

// No page is there to draw into, and drawn to text no effect runs and nothing is pressed or typed.
// So what the parts hand to React is noted as they are drawn.

/** What each layout effect of what is drawn runs again for, the outermost part's first. */
const again: (DependencyList | undefined)[] = [];

/** What is drawn, by its tag, with what it does on a key or as it is sent. */
const parts: { tag: unknown; does: Record<string, ((event: unknown) => void) | undefined> }[] = [];

/** What stands in a field that keeps its text to itself, and is empty at first. */
const TYPED = "sk_test_1";

vi.mock("react", async (original) => {
    const react = await original<typeof import("react")>();
    return {
        ...react,
        useLayoutEffect: (_effect: EffectCallback, on?: DependencyList) => void again.push(on),
        useState: (first: unknown) => react.useState(first === "" ? TYPED : first),
    };
});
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

const SESSION = 2;
const ITEM = {
    kind: "permission",
    requestId: "r",
    toolName: "Bash",
    input: { command: "ls" },
    description: null,
    architect: null,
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

describe("Enter while the Mac cannot be reached", () => {
    const DOWN: LinkStanding = { up: false, kind: "silent", since: 1000, trying: false };
    const QUESTIONS = [
        { question: "Which?", header: "Which", multi: false, options: [{ label: "This" }] },
    ] as unknown as Parameters<typeof unanswered>[0];
    const QUESTION = {
        kind: "asked",
        requestId: "q",
        command: "model",
        said: null,
        questions: QUESTIONS,
    } as unknown as RequestItem;
    const SECRET = {
        kind: "proposal",
        requestId: "s",
        title: "Keep a secret?",
        detail: "",
        secret: "TOKEN",
        accepted: null,
    } as unknown as RequestItem;

    const initial = useStore.getInitialState();
    const before = { ...initial };

    beforeEach(() => {
        vi.spyOn(api, "sessionCommandAnswer").mockResolvedValue();
        vi.spyOn(api, "configAnswerSecret").mockResolvedValue();
        const own = typeOwn(QUESTIONS, unanswered(QUESTIONS), "Neither");
        initial.halfAnswers = { [SESSION]: { q: own } };
        initial.events = { [SESSION]: [] };
    });
    afterEach(() => {
        Object.assign(initial, before);
        vi.restoreAllMocks();
    });

    /** Does what `tag` of `item` does `on` Enter, with the link as `link`. */
    function enter(item: RequestItem, link: LinkStanding, tag: string, on: string) {
        initial.link = link;
        parts.length = 0;
        const request = createElement(Request, { item, sessionId: SESSION });
        renderToStaticMarkup(createElement(Touch, { value: true }, request));
        const does = parts.find((part) => part.tag === tag)?.does[on];
        if (does === undefined) {
            throw new Error(`no ${tag} that does anything ${on}`);
        }
        const target = {};
        const preventDefault = () => undefined;
        does({ key: "Enter", target, currentTarget: target, preventDefault });
    }

    it("sends no answer of one's own, from the field or from the card that has the keys", () => {
        enter(QUESTION, DOWN, "input", "onKeyDown");
        enter(QUESTION, DOWN, "section", "onKeyDown");
        expect(api.sessionCommandAnswer).not.toHaveBeenCalled();
        enter(QUESTION, LINK_UP, "section", "onKeyDown");
        expect(api.sessionCommandAnswer).toHaveBeenCalledTimes(1);
    });

    it("sends no secret", () => {
        enter(SECRET, DOWN, "form", "onSubmit");
        expect(api.configAnswerSecret).not.toHaveBeenCalled();
        enter(SECRET, LINK_UP, "form", "onSubmit");
        expect(api.configAnswerSecret).toHaveBeenCalledTimes(1);
    });
});
