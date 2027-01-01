import { createElement, type EffectCallback } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "./api";
import { sampleProjects } from "./api/mock";
import { ComposerBox } from "./components/ComposerBox";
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

const MARK = "data-gives-answer-keys";

/** An element of the page, as much of one as the hook asks about; `marks` are its attributes. */
class PageElement {
    isContentEditable = false;
    constructor(private readonly marks: string[] = []) {}
    hasAttribute(name: string) {
        return this.marks.includes(name);
    }
}
class TextArea extends PageElement {}
class Input extends PageElement {
    constructor(readonly type: string) {
        super();
    }
}
const messageBox = new TextArea([MARK]);
const unmarked = new TextArea();
const editable = Object.assign(new PageElement(), { isContentEditable: true });
const body = new PageElement();

/** ⌘ and `key` pressed with the keyboard in `target`, and what was left of it for the field. */
function press(key: string, target: PageElement, more = {}) {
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
        vi.stubGlobal("HTMLElement", PageElement);
        vi.stubGlobal("HTMLTextAreaElement", TextArea);
        vi.stubGlobal("HTMLInputElement", Input);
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

    it.each([
        ["the message box", messageBox],
        ["a checkbox", new Input("checkbox")],
        ["nothing in particular", body],
    ])("answer it from %s", (_, target) => {
        expect(press("Enter", target).leftToTheField).toBe(false);
        expect(api.sessionAllow).toHaveBeenCalledExactlyOnceWith(SESSION, "push");
        expect(press("Backspace", target).leftToTheField).toBe(false);
        expect(api.sessionDeny).toHaveBeenCalledTimes(1);
    });

    it.each([
        ["a textarea", unmarked],
        ["a text input", new Input("text")],
        ["an input of a type not known here", new Input("month")],
        ["an editable element", editable],
    ])("are left to %s without any mark, and answer nothing", (_, target) => {
        for (const key of ["Enter", "Backspace"]) {
            expect(press(key, target).leftToTheField, key).toBe(true);
        }
        expect(api.sessionAllow).not.toHaveBeenCalled();
        expect(api.sessionDeny).not.toHaveBeenCalled();
    });

    it("answer nothing as they repeat, still held down, once the field closed", () => {
        press("Enter", unmarked);
        expect(press("Enter", body, { repeat: true }).leftToTheField).toBe(true);
        expect(api.sessionAllow).not.toHaveBeenCalled();
        press("Enter", body);
        expect(api.sessionAllow).toHaveBeenCalledTimes(1);
    });

    it("know the message box by the mark on its textarea, which a comment's has not", () => {
        const message = createElement(ComposerBox, {
            value: "",
            onChange: () => undefined,
            onSend: () => undefined,
            canSend: false,
            placeholder: "",
            files: [],
            onFiles: () => undefined,
            images: [],
            onImages: () => undefined,
        });
        expect(renderToStaticMarkup(message)).toMatch(new RegExp(`<textarea [^>]*${MARK}="true"`));
        const comment = createElement(CommentBox, {
            said: "",
            onSay: () => undefined,
            onDone: () => undefined,
        });
        expect(renderToStaticMarkup(comment)).not.toContain(MARK);
    });
});
