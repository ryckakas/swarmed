import { describe, expect, it } from "vitest";
import { actionFor, isHeld, type KeyLike, noInput } from "./input";

const key = (code: string, more: Partial<KeyLike> = {}): KeyLike => ({
    code,
    metaKey: false,
    ctrlKey: false,
    altKey: false,
    ...more,
});

describe("input", () => {
    it("maps the arrows and WASD to moving", () => {
        expect(["ArrowUp", "KeyW"].map((code) => actionFor(key(code)))).toEqual(["up", "up"]);
        expect(["ArrowDown", "KeyS"].map((code) => actionFor(key(code)))).toEqual(["down", "down"]);
        expect(["ArrowLeft", "KeyA"].map((code) => actionFor(key(code)))).toEqual(["left", "left"]);
        expect(["ArrowRight", "KeyD"].map((code) => actionFor(key(code)))).toEqual([
            "right",
            "right",
        ]);
    });

    it("maps Space and J to fire, P to pause, Escape to halt, Enter to confirm and M to sound", () => {
        expect(actionFor(key("Space"))).toBe("fire");
        expect(actionFor(key("KeyJ"))).toBe("fire");
        expect(actionFor(key("KeyP"))).toBe("pause");
        expect(actionFor(key("Escape"))).toBe("halt");
        expect(actionFor(key("Enter"))).toBe("confirm");
        expect(actionFor(key("KeyM"))).toBe("sound");
    });

    it("maps R to restarting, pressed once, and never with ⌘", () => {
        expect(actionFor(key("KeyR"))).toBe("restart");
        expect(isHeld("restart")).toBe(false);
        expect(actionFor(key("KeyR", { metaKey: true }))).toBeNull();
    });

    it("maps Q to the gun before and E to the gun after, each pressed once", () => {
        expect(actionFor(key("KeyQ"))).toBe("previous");
        expect(actionFor(key("KeyE"))).toBe("next");
        expect(isHeld("previous")).toBe(false);
        expect(isHeld("next")).toBe(false);
        expect(actionFor(key("KeyE", { metaKey: true }))).toBeNull();
    });

    it("maps F to switching the held gun's mode, pressed once, and never with ⌘", () => {
        expect(actionFor(key("KeyF"))).toBe("mode");
        expect(isHeld("mode")).toBe(false);
        expect(actionFor(key("KeyF", { metaKey: true }))).toBeNull();
        expect(actionFor(key("KeyF", { ctrlKey: true }))).toBeNull();
    });

    it("maps K and X to secondary fire, held, L and C to the shield and H and Z to a medkit", () => {
        expect(["KeyK", "KeyX"].map((code) => actionFor(key(code)))).toEqual([
            "secondary",
            "secondary",
        ]);
        expect(["KeyL", "KeyC"].map((code) => actionFor(key(code)))).toEqual(["shield", "shield"]);
        expect(["KeyH", "KeyZ"].map((code) => actionFor(key(code)))).toEqual(["medkit", "medkit"]);
        // The key labelled Z on a German (QWERTZ) keyboard.
        expect(actionFor(key("KeyY"))).toBe("medkit");
        expect(isHeld("secondary")).toBe(true);
        expect(isHeld("shield")).toBe(false);
        expect(isHeld("medkit")).toBe(false);
        expect(noInput().secondary).toBe(false);
        expect(actionFor(key("KeyC", { metaKey: true }))).toBeNull();
        expect(actionFor(key("KeyZ", { ctrlKey: true }))).toBeNull();
    });

    it("takes no other key, and none held with ⌘, Ctrl or Alt", () => {
        for (const code of ["KeyT", "Tab", "Backspace", "Digit1", "KeyV", "toString", ""]) {
            expect(actionFor(key(code))).toBeNull();
        }
        expect(actionFor(key("KeyW", { metaKey: true }))).toBeNull();
        expect(actionFor(key("Enter", { ctrlKey: true }))).toBeNull();
        expect(actionFor(key("Space", { altKey: true }))).toBeNull();
    });

    it("holds moving and firing, and presses the rest once", () => {
        expect(isHeld("fire")).toBe(true);
        expect(isHeld("left")).toBe(true);
        expect(isHeld("pause")).toBe(false);
        expect(isHeld("confirm")).toBe(false);
        expect(isHeld("halt")).toBe(false);
        expect(isHeld("sound")).toBe(false);
    });
});
