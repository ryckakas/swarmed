import { describe, expect, it } from "vitest";
import { GAME_KEYS, gameScale, mascotShown, takesKeyboard } from "./gameLauncher";

// The game's table of keys (`game/input.ts`), read as text: the app takes nothing of the game but
// its index, lazily, and a test may read the game's sources only so (`game/boundary.test.ts`).
const INPUT =
    Object.values(
        import.meta.glob<string>("./game/input.ts", {
            query: "?raw",
            import: "default",
            eager: true,
        }),
    )[0] ?? "";

/** The keys the game takes, by their `code`, as its table of actions names them. */
function gameCodes(): string[] {
    const table = /const ACTIONS\b[^{]*\{([^}]*)\}/.exec(INPUT)?.[1] ?? "";
    return Array.from(table.matchAll(/^\s*(\w+):/gm), (match) => match[1] ?? "");
}

/** What the panel's head shows for each key the game takes, by its `code`. */
const SHOWN: Readonly<Record<string, string>> = {
    ArrowUp: "←↑↓→",
    ArrowDown: "←↑↓→",
    ArrowLeft: "←↑↓→",
    ArrowRight: "←↑↓→",
    KeyW: "WASD",
    KeyA: "WASD",
    KeyS: "WASD",
    KeyD: "WASD",
    Space: "Space",
    KeyJ: "J",
    KeyK: "K",
    KeyX: "X",
    KeyL: "L",
    KeyC: "C",
    KeyH: "H",
    KeyZ: "Z",
    // The key labelled Z on a German (QWERTZ) keyboard, which the head shows as Z.
    KeyY: "Z",
    KeyQ: "Q",
    KeyE: "E",
    KeyF: "F",
    KeyP: "P",
    KeyR: "R",
    KeyM: "M",
};

/**
 * Keys the head leaves to the game's own screens, to keep its line short: Escape, which only
 * pauses; Enter, which starts and goes on, as the screens say.
 */
const LEFT_TO_SCREENS: readonly string[] = ["Escape", "Enter", "NumpadEnter"];

describe("GAME_KEYS", () => {
    it("lists every key the game takes, but those left to its screens", () => {
        const codes = gameCodes();
        expect(codes).toEqual(
            expect.arrayContaining([
                "ArrowUp",
                "Space",
                "KeyJ",
                "KeyK",
                "KeyX",
                "KeyL",
                "KeyC",
                "KeyH",
                "KeyZ",
                "KeyQ",
                "KeyE",
                "KeyF",
                "KeyR",
                "KeyM",
            ]),
        );
        const listed = GAME_KEYS.flatMap((hint) => hint.keys);
        const missing = codes.filter(
            (code) => !(LEFT_TO_SCREENS.includes(code) || listed.includes(SHOWN[code] ?? code)),
        );
        expect(missing).toEqual([]);
    });

    it("lists them in the order the game's title does", () => {
        expect(GAME_KEYS.map((hint) => hint.does)).toEqual([
            "move",
            "fire",
            "super",
            "shield",
            "medkit",
            "switch gun",
            "gun mode",
            "pause",
            "restart",
            "sound",
        ]);
    });
});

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
