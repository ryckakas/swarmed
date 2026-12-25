import { describe, expect, it } from "vitest";
import { showsPhoneScreens, suitsPhoneScreens } from "./phoneScreens";

/** A phone held upright, in a browser elsewhere. */
const PHONE = {
    remote: true,
    width: 412,
    shortSide: 412,
    coarse: true,
    always: false,
    full: false,
};

/** A computer's browser, elsewhere too. */
const COMPUTER = { ...PHONE, width: 1280, shortSide: 900, coarse: false };

describe("showsPhoneScreens", () => {
    it("shows them on a phone, upright, on its side and with its keyboard open", () => {
        expect(showsPhoneScreens(PHONE)).toBe(true);
        // On its side the window is wide; the keyboard takes of its height alone.
        expect(showsPhoneScreens({ ...PHONE, width: 915 })).toBe(true);
    });

    it("shows them in a narrow window on a computer, and not in a wide one", () => {
        expect(showsPhoneScreens({ ...COMPUTER, width: 640 })).toBe(true);
        expect(showsPhoneScreens({ ...COMPUTER, width: 641 })).toBe(false);
        expect(showsPhoneScreens(COMPUTER)).toBe(false);
    });

    it("leaves a tablet the full window, but for one narrow beside another app", () => {
        const tablet = { ...PHONE, width: 768, shortSide: 768 };
        expect(showsPhoneScreens(tablet)).toBe(false);
        expect(showsPhoneScreens({ ...tablet, width: 1024 })).toBe(false);
        expect(showsPhoneScreens({ ...tablet, width: 375 })).toBe(true);
    });

    it("takes a low screen used with a pointer for no phone", () => {
        expect(showsPhoneScreens({ ...COMPUTER, width: 800, shortSide: 480 })).toBe(false);
    });

    it("never shows them in the app's own windows, however narrow", () => {
        expect(showsPhoneScreens({ ...PHONE, remote: false })).toBe(false);
        expect(suitsPhoneScreens({ ...PHONE, remote: false })).toBe(false);
    });

    it("shows the full window once the user chose it, where they would suit all the same", () => {
        expect(showsPhoneScreens({ ...PHONE, full: true })).toBe(false);
        expect(suitsPhoneScreens(PHONE)).toBe(true);
    });

    it("shows nothing else where they are all there is, at any width and whatever was chosen", () => {
        expect(showsPhoneScreens({ ...COMPUTER, always: true })).toBe(true);
        expect(showsPhoneScreens({ ...PHONE, always: true, full: true })).toBe(true);
        expect(showsPhoneScreens({ ...COMPUTER, always: true, full: true })).toBe(true);
    });
});
