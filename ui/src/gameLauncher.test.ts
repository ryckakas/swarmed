import { describe, expect, it } from "vitest";
import { gameScale, mascotShown, takesKeyboard } from "./gameLauncher";

describe("gameScale", () => {
    it("steps in whole numbers with the width", () => {
        expect(gameScale(639, 2000)).toBe(1);
        expect(gameScale(640, 2000)).toBe(2);
        expect(gameScale(959, 2000)).toBe(2);
        expect(gameScale(960, 2000)).toBe(3);
    });

    it("takes no more than half the window's height", () => {
        expect(gameScale(2000, 719)).toBe(1);
        expect(gameScale(2000, 720)).toBe(2);
        expect(gameScale(2000, 1079)).toBe(2);
        expect(gameScale(2000, 1080)).toBe(3);
    });

    it("is never larger than 3", () => {
        expect(gameScale(10_000, 10_000)).toBe(3);
    });

    it("is never smaller than 1, however little room there is", () => {
        expect(gameScale(100, 100)).toBe(1);
        expect(gameScale(0, 0)).toBe(1);
    });
});

describe("mascotShown", () => {
    it("is shown with the swarm's words", () => {
        expect(mascotShown("colony")).toBe(true);
        expect(mascotShown("swarm")).toBe(true);
    });

    it("is shown before the settings are read, as the default style is a swarm's", () => {
        expect(mascotShown(undefined)).toBe(true);
    });

    it("is hidden with plain words", () => {
        expect(mascotShown("plain")).toBe(false);
    });
});

describe("takesKeyboard", () => {
    const body = { tagName: "BODY" };
    const mascot = { tagName: "BUTTON" };

    it("takes it from the mascot that was clicked or pressed", () => {
        expect(takesKeyboard(mascot, mascot, body)).toBe(true);
    });

    it("takes it while nothing has it, as a click leaves a button in WebKit", () => {
        expect(takesKeyboard(body, mascot, body)).toBe(true);
        expect(takesKeyboard(null, mascot, body)).toBe(true);
    });

    it("leaves it where the user put it while the game was on its way", () => {
        const box = { tagName: "TEXTAREA", value: "" };
        expect(takesKeyboard(box, mascot, body)).toBe(false);
        expect(takesKeyboard({ tagName: "BUTTON" }, mascot, body)).toBe(false);
    });
});
