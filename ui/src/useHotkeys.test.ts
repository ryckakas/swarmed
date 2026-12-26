import { createElement, type EffectCallback } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "./api";
import { sampleProjects } from "./api/mock";
import { CommentBox } from "./components/DiffRows";
import { useStore } from "./store";
import { useHotkeys } from "./useHotkeys";

// No page is there to press keys in: what the hook listens with is taken as it starts to, and
// given presses that say no more of a page than it asks.
vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    useEffect: (effect: EffectCallback) => void effect(),
}));

const SESSION = 3;
const heard = new Map<string, (event: unknown) => void>();

/** A field of the page, inside whatever `within` matches. */
class Field {
    constructor(private readonly within: string | null) {}
    closest(selector: string) {
        return selector === this.within ? this : null;
    }
}
const inTheMessageBox = new Field(null);
const inACommentBox = new Field("[data-keeps-answer-keys]");

/** ⌘ and `key` pressed with the keyboard in `target`, and what was left of it for the field. */
function press(key: string, target: Field, more = {}) {
    const event = {
        key,
        code: key,
        metaKey: true,
        ctrlKey: false,
        altKey: false,
        shiftKey: false,
        repeat: false,
        target,
        preventDefault: vi.fn(),
        stopPropagation: vi.fn(),
        ...more,
    };
    heard.get("keydown")?.(event);
    return {
        leftToTheField:
            event.preventDefault.mock.calls.length + event.stopPropagation.mock.calls.length === 0,
    };
}

describe("⌘↩ and ⌘⌫ while the agent waits for an answer", () => {
    beforeEach(() => {
        vi.stubGlobal("Element", Field);
        vi.stubGlobal("window", {
            addEventListener: (name: string, hear: (event: unknown) => void) =>
                heard.set(name, hear),
        });
        vi.stubGlobal("document", { addEventListener: () => undefined, querySelector: () => null });
        useStore.setState({
            projects: sampleProjects(),
            selectedSessionId: SESSION,
            events: { [SESSION]: [] },
            windowOf: null,
        });
        useStore.getState().apply({
            session_id: SESSION,
            event: {
                type: "permission_request",
                request_id: "push",
                tool_name: "Bash",
                input: { command: "git push" },
                description: null,
            },
            status: "waiting",
        });
        vi.spyOn(api, "sessionAllow").mockResolvedValue();
        vi.spyOn(api, "sessionDeny").mockResolvedValue();
        useHotkeys();
    });
    afterEach(() => {
        heard.clear();
        vi.unstubAllGlobals();
        vi.restoreAllMocks();
    });

    it("answer it from the message box", () => {
        expect(press("Enter", inTheMessageBox).leftToTheField).toBe(false);
        expect(api.sessionAllow).toHaveBeenCalledExactlyOnceWith(SESSION, "push");
        expect(press("Backspace", inTheMessageBox).leftToTheField).toBe(false);
        expect(api.sessionDeny).toHaveBeenCalledTimes(1);
    });

    it("are left to a box a comment is written in, and answer nothing", () => {
        for (const key of ["Enter", "Backspace"]) {
            expect(press(key, inACommentBox).leftToTheField, key).toBe(true);
        }
        expect(api.sessionAllow).not.toHaveBeenCalled();
        expect(api.sessionDeny).not.toHaveBeenCalled();
    });

    it("answer nothing as they repeat, still held down, once the box closed", () => {
        press("Enter", inACommentBox);
        expect(press("Enter", inTheMessageBox, { repeat: true }).leftToTheField).toBe(true);
        expect(api.sessionAllow).not.toHaveBeenCalled();
        press("Enter", inTheMessageBox);
        expect(api.sessionAllow).toHaveBeenCalledTimes(1);
    });

    it("know that box by what it is marked with", () => {
        const box = createElement(CommentBox, {
            said: "",
            onSay: () => undefined,
            onDone: () => undefined,
        });
        expect(renderToStaticMarkup(box)).toMatch(/^<form [^>]*data-keeps-answer-keys="true"/);
    });
});
