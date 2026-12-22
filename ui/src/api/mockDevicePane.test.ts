import { describe, expect, it } from "vitest";
import { newPhone, type Phone, touched, wheelEnded, wheeled } from "./mockDevicePane";

/** The middle of the home screen's first tile, the Shop, and of an app's field. */
const SHOP_TILE = { x: 0.125, y: 0.4433 };
const FIELD = { x: 0.5, y: 0.1617 };

function tap(phone: Phone, at: { x: number; y: number }) {
    touched(phone, { id: 0, ...at, down: true });
    touched(phone, { id: 0, ...at, down: false });
}

describe("the sample emulator's wheel", () => {
    it("leaves a tap on a tile to open its app", () => {
        const phone = newPhone();
        tap(phone, SHOP_TILE);
        expect(phone.view).toBe("app");
        expect(phone.app?.id).toBe("shop");
    });

    it("opens nothing for a scroll too short to pass a tap's slop", () => {
        const phone = newPhone();
        wheeled(phone, { ...SHOP_TILE, dx: 0, dy: 0.001 });
        expect(phone.fingers.size).toBe(0);
        expect(wheelEnded(phone)).toBe(false);
        expect(phone.view).toBe("home");
        expect(phone.wheel).toBeNull();
    });

    it("presses once a scroll adds up past the slop, moved by all of it at once, and never taps", () => {
        const phone = newPhone();
        tap(phone, SHOP_TILE);
        // Its field takes the keyboard, so the list is shorter than the room it has.
        tap(phone, FIELD);
        expect(phone.focused).toBe(true);
        const scroll = { x: 0.5, y: 0.6, dx: 0, dy: 0.01 };
        wheeled(phone, scroll);
        wheeled(phone, scroll);
        expect(phone.fingers.size).toBe(0);
        expect(phone.scroll).toBe(0);
        wheeled(phone, scroll);
        expect(phone.fingers.has(9)).toBe(true);
        expect(phone.scroll).toBeCloseTo(72);
        wheeled(phone, scroll);
        expect(phone.scroll).toBeCloseTo(96);
        expect(wheelEnded(phone)).toBe(true);
        expect(phone.fingers.size).toBe(0);
        expect(phone.view).toBe("app");
        expect(phone.focused).toBe(true);
    });

    it("starts afresh after a scroll too short to press", () => {
        const phone = newPhone();
        wheeled(phone, { ...SHOP_TILE, dx: 0, dy: 0.01 });
        wheelEnded(phone);
        wheeled(phone, { x: 0.5, y: 0.9, dx: 0, dy: 0.01 });
        expect(phone.wheel).toEqual({ x: 0.5, y: 0.9, dx: 0, dy: 0.01 });
    });
});
