import { describe, expect, it } from "vitest";
import { editTakesKeys, focusIsFree, focusIsIdle } from "./focus";

describe("focusIsFree", () => {
    const body = { tagName: "BODY" };

    it("is while nothing has the keyboard", () => {
        expect(focusIsFree(body, body)).toBe(true);
        expect(focusIsFree(null, body)).toBe(true);
    });

    it("is not while a text field, the terminal or a button has it", () => {
        expect(focusIsFree({ tagName: "TEXTAREA" }, body)).toBe(false);
        expect(focusIsFree({ tagName: "INPUT" }, body)).toBe(false);
        expect(focusIsFree({ tagName: "DIV", isContentEditable: true }, body)).toBe(false);
        expect(focusIsFree({ tagName: "BUTTON" }, body)).toBe(false);
    });
});

describe("editTakesKeys", () => {
    const body = { tagName: "BODY" };
    const typing = { tagName: "TEXTAREA", value: "half a mess" };

    it("does once the user opened the edit, whatever had the keyboard", () => {
        const opened = { opened: true, chosen: true };
        expect(editTakesKeys(opened, { tagName: "BUTTON" }, body)).toBe(true);
        expect(editTakesKeys(opened, typing, body)).toBe(true);
    });

    it("does not by itself while the user types elsewhere, nor in a session beside theirs", () => {
        const byItself = { opened: false, chosen: true };
        expect(editTakesKeys(byItself, typing, body)).toBe(false);
        expect(editTakesKeys(byItself, { tagName: "TEXTAREA", value: "" }, body)).toBe(false);
        expect(editTakesKeys(byItself, body, body)).toBe(true);
        expect(editTakesKeys({ opened: false, chosen: false }, body, body)).toBe(false);
    });
});

describe("focusIsIdle", () => {
    const body = { tagName: "BODY" };

    it("is while nothing has the keyboard, or an empty text box has it", () => {
        expect(focusIsIdle(body, body)).toBe(true);
        expect(focusIsIdle(null, body)).toBe(true);
        expect(focusIsIdle({ tagName: "TEXTAREA", value: "" }, body)).toBe(true);
    });

    it("is not once something is typed, or while anything else has the keyboard", () => {
        expect(focusIsIdle({ tagName: "TEXTAREA", value: "next" }, body)).toBe(false);
        expect(focusIsIdle({ tagName: "INPUT", value: "" }, body)).toBe(false);
        expect(focusIsIdle({ tagName: "BUTTON" }, body)).toBe(false);
    });
});
