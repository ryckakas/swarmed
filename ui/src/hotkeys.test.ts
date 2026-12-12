import { describe, expect, it } from "vitest";
import {
    boxShortcut,
    HOTKEYS,
    type HotkeyId,
    keyCaps,
    letsGoOf,
    listedHotkeys,
    matchHotkey,
    stepThrough,
    worksInSessionWindow,
    writtenHotkey,
} from "./hotkeys";

const press = (key: string, held: string[] = []) => ({
    key,
    metaKey: held.includes("cmd"),
    ctrlKey: held.includes("ctrl"),
    shiftKey: held.includes("shift"),
    altKey: held.includes("alt"),
});

describe("matchHotkey", () => {
    it("matches a key with exactly its modifiers", () => {
        expect(matchHotkey(press("n", ["cmd"]))).toBe("new-task");
        expect(matchHotkey(press("W", ["cmd", "shift"]))).toBe("close-session");
        expect(matchHotkey(press("`", ["ctrl"]))).toBe("toggle-terminal");
        expect(matchHotkey(press("Enter", ["cmd"]))).toBe("allow");
        expect(matchHotkey(press("3", ["cmd"]))).toBe("session-3");
        expect(matchHotkey(press("ArrowUp", ["cmd", "alt"]))).toBe("move-up");
        expect(matchHotkey(press("ArrowDown", ["cmd", "alt"]))).toBe("move-down");
        expect(matchHotkey(press("L", ["cmd", "shift"]))).toBe("quote");
        expect(matchHotkey(press("ArrowRight", ["cmd", "alt"]))).toBe("guide-next");
        expect(matchHotkey(press("ArrowLeft", ["cmd", "alt"]))).toBe("guide-back");
        expect(matchHotkey(press("k", ["cmd"]))).toBe("palette");
        expect(matchHotkey(press("K", ["cmd"]))).toBe("palette");
        expect(matchHotkey(press(";", ["cmd"]))).toBe("side-chat");
        expect(matchHotkey(press(";"))).toBeNull();
        // Plain arrows stay with the sidebar, which moves the focus between its rows.
        expect(matchHotkey(press("ArrowUp"))).toBeNull();
    });

    it("is nothing for plain typing, and leaves the system's own shortcuts alone", () => {
        expect(matchHotkey(press("n"))).toBeNull();
        expect(matchHotkey(press("n", ["cmd", "alt"]))).toBeNull();
        for (const taken of ["w", "q", "m", "h", "c", "v", "x", "a", "z"]) {
            expect(matchHotkey(press(taken, ["cmd"]))).toBeNull();
        }
    });

    it("reads a shifted symbol as the key it sits on", () => {
        expect(matchHotkey(press("+", ["cmd", "shift"]))).toBeNull();
        expect(matchHotkey(press("?", ["cmd"]))).toBe("shortcuts");
    });

    it("matches split view's keys, with Shift's symbols read as the keys they sit on", () => {
        expect(matchHotkey(press("\\", ["cmd"]))).toBe("split");
        expect(matchHotkey(press("\\", ["cmd", "shift"]))).toBe("arrange-panes");
        expect(matchHotkey(press("|", ["cmd", "shift"]))).toBe("arrange-panes");
        expect(matchHotkey(press("[", ["cmd", "shift"]))).toBe("previous-pane");
        expect(matchHotkey(press("{", ["cmd", "shift"]))).toBe("previous-pane");
        expect(matchHotkey(press("]", ["cmd", "shift"]))).toBe("next-pane");
        expect(matchHotkey(press("}", ["cmd", "shift"]))).toBe("next-pane");
        // Without Shift they stay the sidebar's steps.
        expect(matchHotkey(press("[", ["cmd"]))).toBe("previous-session");
        expect(matchHotkey(press("]", ["cmd"]))).toBe("next-session");
    });

    it("has no two shortcuts on the same keys", () => {
        const keys = HOTKEYS.map((hotkey) => hotkey.keys);
        expect(new Set(keys).size).toBe(keys.length);
    });
});

describe("listedHotkeys", () => {
    it("shows the nine numbered shortcuts as one line, where they were", () => {
        const listed = listedHotkeys();
        expect(listed).toHaveLength(HOTKEYS.length - 8);
        const nine = listed.find((hotkey) => hotkey.keys === "cmd+1…9");
        expect(nine?.group).toBe("Sessions");
        expect(keyCaps(nine?.keys ?? "")).toEqual(["⌘", "1…9"]);
    });

    it("lists the palette right after the search, as ⌘K", () => {
        const ids = HOTKEYS.map((hotkey) => hotkey.id);
        expect(ids.indexOf("palette")).toBe(ids.indexOf("search") + 1);
        const palette = listedHotkeys().find((hotkey) => hotkey.keys === "cmd+k");
        expect(palette?.group).toBe("Sessions");
        expect(keyCaps(palette?.keys ?? "")).toEqual(["⌘", "K"]);
    });
});

describe("keyCaps", () => {
    it("writes a shortcut the way macOS does", () => {
        expect(keyCaps("cmd+shift+w")).toEqual(["⌘", "⇧", "W"]);
        expect(keyCaps("ctrl+`")).toEqual(["⌃", "`"]);
        expect(keyCaps("cmd+enter")).toEqual(["⌘", "↩"]);
        expect(keyCaps("alt+click")).toEqual(["⌥", "Click"]);
    });

    it("writes a shortcut of the table in one piece", () => {
        expect(writtenHotkey("move-up")).toBe("⌘⌥↑");
        expect(writtenHotkey("guide-next")).toBe("⌘⌥→");
        expect(writtenHotkey("guide-back")).toBe("⌘⌥←");
        expect(writtenHotkey("close-session")).toBe("⌘⇧W");
        expect(writtenHotkey("split")).toBe("⌘\\");
        expect(writtenHotkey("arrange-panes")).toBe("⌘⇧\\");
        expect(writtenHotkey("previous-pane")).toBe("⌘⇧[");
        expect(writtenHotkey("next-pane")).toBe("⌘⇧]");
    });
});

describe("stepThrough", () => {
    it("moves one step and wraps round at both ends", () => {
        expect(stepThrough([4, 7, 9], 7, 1)).toBe(9);
        expect(stepThrough([4, 7, 9], 9, 1)).toBe(4);
        expect(stepThrough([4, 7, 9], 4, -1)).toBe(9);
    });

    it("starts at the first when nothing is selected, and has nowhere to go in an empty list", () => {
        expect(stepThrough([4, 7], null, 1)).toBe(4);
        expect(stepThrough([], 4, 1)).toBeNull();
    });
});

describe("boxShortcut", () => {
    const sendNow = () => undefined;
    const sendLater = () => undefined;

    it("sends now, or opens Send later, where the box offers it", () => {
        expect(boxShortcut("send-now", { sendNow, sendLater })).toBe(sendNow);
        expect(boxShortcut("send-later", { sendNow, sendLater })).toBe(sendLater);
    });

    it("takes Send later where it is not offered, doing nothing, so Enter never sends", () => {
        const act = boxShortcut("send-later", { sendNow, sendLater: undefined });
        expect(act).not.toBeNull();
        expect(act?.()).toBeUndefined();
    });

    it("leaves every other key to the window, or to Enter", () => {
        expect(boxShortcut(null, { sendNow, sendLater })).toBeNull();
        expect(boxShortcut("search", { sendNow, sendLater })).toBeNull();
    });
});

describe("worksInSessionWindow", () => {
    it("lets the shortcuts that act on the session in it work there", () => {
        const ids = ["allow", "deny", "toggle-terminal", "close-session", "focus-message"];
        for (const id of [...ids, "send-now", "send-later"]) {
            expect(worksInSessionWindow(id as HotkeyId)).toBe(true);
        }
    });

    it("leaves the sidebar's, the panes' and the dialogs' to the main window", () => {
        for (const id of ["session-1", "next-session", "split", "search", "inbox", "new-task"]) {
            expect(worksInSessionWindow(id as HotkeyId)).toBe(false);
        }
    });
});

describe("letsGoOf", () => {
    it("lets go of the key held to talk with any of its keys, ⌘ and ⇧ too", () => {
        for (const key of ["m", "M", "Meta", "Shift"]) {
            expect(letsGoOf("dictate", key), key).toBe(true);
        }
    });

    it("keeps holding it for any other key", () => {
        for (const key of ["n", "Alt", "Control", "Enter", "Escape"]) {
            expect(letsGoOf("dictate", key), key).toBe(false);
        }
    });

    it("works in a session's own window, where its box is", () => {
        expect(worksInSessionWindow("dictate")).toBe(true);
    });
});
