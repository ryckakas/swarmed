import { describe, expect, it } from "vitest";
import type { DeviceEvent } from "./api/types";
import {
    addedWheel,
    asksAgainAfter,
    aspectOf,
    DEVICE_WIDTH,
    type DeviceKeyLike,
    deviceAskedFor,
    deviceKeyOf,
    deviceRestartTo,
    deviceStanding,
    FINGERS,
    type Fingers,
    fingersLetGo,
    fractionAt,
    frameOf,
    type KeysDown,
    keysLetGo,
    leftOut,
    leftOutNote,
    lostSaid,
    NO_FINGERS,
    NO_KEYS,
    PHONE_SHAPE,
    pictureIn,
    pictureLost,
    pressesFinger,
    showsPictures,
    touchOf,
    wheelOf,
} from "./devicePane";
import { clampWidth } from "./resize";

/** A box 200 wide and 400 tall, 100 from the left and 50 from the top. */
const box = { left: 100, top: 50, width: 200, height: 400 };
/** A picture of the box's own shape. */
const same = { width: 1080, height: 2160 };
/** A picture twice as tall as it is wide in a box that is wider: drawn 150 wide, in the middle. */
const wide = { left: 0, top: 0, width: 300, height: 300 };
const tall = { width: 500, height: 1000 };

describe("pictureIn", () => {
    it("is the box for a picture of its shape", () => {
        expect(pictureIn(box, same)).toEqual(box);
    });

    it("draws a picture of another shape whole and in the middle", () => {
        expect(pictureIn(wide, tall)).toEqual({ left: 75, top: 0, width: 150, height: 300 });
        expect(pictureIn({ left: 0, top: 0, width: 300, height: 900 }, tall)).toEqual({
            left: 0,
            top: 150,
            width: 300,
            height: 600,
        });
    });

    it("takes a phone's shape for a picture that has none yet", () => {
        expect(aspectOf({ width: 0, height: 0 })).toBe(aspectOf(PHONE_SHAPE));
        expect(aspectOf(PHONE_SHAPE)).toBeCloseTo(0.45);
    });
});

describe("fractionAt", () => {
    it("says where a point is as fractions of the picture", () => {
        expect(fractionAt(100, 50, box, same)).toEqual({ x: 0, y: 0 });
        expect(fractionAt(200, 250, box, same)).toEqual({ x: 0.5, y: 0.5 });
        expect(fractionAt(300, 450, box, same)).toEqual({ x: 1, y: 1 });
        expect(fractionAt(150, 150, box, same)).toEqual({ x: 0.25, y: 0.25 });
    });

    it("measures from the picture drawn, not from its box, when their shapes differ", () => {
        expect(fractionAt(75, 0, wide, tall)).toEqual({ x: 0, y: 0 });
        expect(fractionAt(150, 150, wide, tall)).toEqual({ x: 0.5, y: 0.5 });
        expect(fractionAt(225, 300, wide, tall)).toEqual({ x: 1, y: 1 });
    });

    it("finds nothing beside the picture, unless kept to its edges", () => {
        expect(fractionAt(40, 150, wide, tall)).toBeNull();
        expect(fractionAt(260, 150, wide, tall)).toBeNull();
        expect(fractionAt(40, 150, wide, tall, true)).toEqual({ x: 0, y: 0.5 });
        expect(fractionAt(400, 900, wide, tall, true)).toEqual({ x: 1, y: 1 });
    });

    it("rounds to a ten-thousandth", () => {
        expect(fractionAt(100 + 200 / 3, 50, box, same)).toEqual({ x: 0.3333, y: 0 });
    });
});

describe("touchOf", () => {
    const where = { box, picture: same };
    const at = (clientX: number, clientY: number) => ({ clientX, clientY });

    it("presses a finger on the picture, moves it while pressed and lifts it", () => {
        const down = touchOf("down", 7, at(200, 250), where, NO_FINGERS);
        expect(down.touch).toEqual({ id: 0, x: 0.5, y: 0.5, down: true });
        expect(down.fingers.get(7)?.slot).toBe(0);
        const moved = touchOf("move", 7, at(150, 150), where, down.fingers);
        expect(moved.touch).toEqual({ id: 0, x: 0.25, y: 0.25, down: true });
        const up = touchOf("up", 7, at(150, 150), where, moved.fingers);
        expect(up.touch).toEqual({ id: 0, x: 0.25, y: 0.25, down: false });
        expect(up.fingers.size).toBe(0);
    });

    it("sends nothing for a pointer that moves or lifts without pressing, as a mouse hovers", () => {
        expect(touchOf("move", 1, at(200, 250), where, NO_FINGERS).touch).toBeNull();
        expect(touchOf("up", 1, at(200, 250), where, NO_FINGERS).touch).toBeNull();
        expect(touchOf("cancel", 1, at(200, 250), where, NO_FINGERS).touch).toBeNull();
    });

    it("presses nothing beside the picture, and keeps a finger that slides off to its edge", () => {
        const beside = { box: wide, picture: tall };
        expect(touchOf("down", 1, at(10, 10), beside, NO_FINGERS)).toEqual({
            fingers: NO_FINGERS,
            touch: null,
        });
        const down = touchOf("down", 1, at(150, 150), beside, NO_FINGERS);
        const slid = touchOf("move", 1, at(10, -20), beside, down.fingers);
        expect(slid.touch).toEqual({ id: 0, x: 0, y: 0, down: true });
        expect(touchOf("cancel", 1, at(10, -20), beside, slid.fingers).touch).toEqual({
            id: 0,
            x: 0,
            y: 0,
            down: false,
        });
    });

    it("gives each finger the lowest slot free, and none past 8: 9 is the wheel's", () => {
        const first = touchOf("down", 11, at(200, 250), where, NO_FINGERS);
        const second = touchOf("down", 12, at(200, 250), where, first.fingers);
        expect(second.touch?.id).toBe(1);
        const lifted = touchOf("up", 11, at(200, 250), where, second.fingers);
        const third = touchOf("down", 13, at(200, 250), where, lifted.fingers);
        expect(third.touch?.id).toBe(0);
        expect(FINGERS).toBe(9);
        const pressed = (count: number): Fingers =>
            new Map([...Array(count).keys()].map((slot) => [slot, { slot, x: 0.5, y: 0.5 }]));
        expect(touchOf("down", 98, at(200, 250), where, pressed(8)).touch?.id).toBe(8);
        expect(touchOf("down", 99, at(200, 250), where, pressed(FINGERS)).touch).toBeNull();
    });

    it("does not press twice for a pointer pressed already", () => {
        const down = touchOf("down", 1, at(200, 250), where, NO_FINGERS);
        expect(touchOf("down", 1, at(200, 250), where, down.fingers)).toEqual({
            fingers: down.fingers,
            touch: null,
        });
    });
});

describe("pressesFinger", () => {
    it("presses for a touch, a pen and the mouse's main button", () => {
        expect(pressesFinger({ pointerType: "touch", button: 0 })).toBe(true);
        expect(pressesFinger({ pointerType: "pen", button: 0 })).toBe(true);
        expect(pressesFinger({ pointerType: "mouse", button: 0 })).toBe(true);
    });

    it("presses nothing for the mouse's other buttons", () => {
        for (const button of [1, 2, 3, 4]) {
            expect(pressesFinger({ pointerType: "mouse", button })).toBe(false);
        }
    });
});

describe("fingersLetGo", () => {
    const where = { box, picture: same };
    const at = (clientX: number, clientY: number) => ({ clientX, clientY });

    it("lets every finger go where it last pressed, by its slot", () => {
        const first = touchOf("down", 11, at(200, 250), where, NO_FINGERS);
        const second = touchOf("down", 12, at(150, 150), where, first.fingers);
        const moved = touchOf("move", 11, at(250, 350), where, second.fingers);
        expect(fingersLetGo(moved.fingers)).toEqual([
            { id: 0, x: 0.75, y: 0.75, down: false },
            { id: 1, x: 0.25, y: 0.25, down: false },
        ]);
        expect(fingersLetGo(NO_FINGERS)).toEqual([]);
    });

    it("frees every slot once they are let go, so the next press is not swallowed", () => {
        const down = touchOf("down", 1, at(200, 250), where, NO_FINGERS);
        // The pane lost the finger's lift; once it is let go, the pointer presses again.
        expect(touchOf("down", 1, at(200, 250), where, down.fingers).touch).toBeNull();
        expect(touchOf("down", 1, at(200, 250), where, NO_FINGERS).touch).toEqual({
            id: 0,
            x: 0.5,
            y: 0.5,
            down: true,
        });
    });
});

describe("deviceKeyOf", () => {
    const key = (over: Partial<DeviceKeyLike> = {}): DeviceKeyLike => ({
        key: "a",
        code: "KeyA",
        altKey: false,
        metaKey: false,
        isComposing: false,
        defaultPrevented: false,
        ...over,
    });
    /** What a key sends, the keys down before it being `down`. */
    const sent = (kind: "down" | "up", over: Partial<DeviceKeyLike>, down = NO_KEYS) =>
        deviceKeyOf(kind, key(over), down).sent;
    /** The keys down once each key of `keys` has gone down, in turn. */
    const pressed = (...keys: Partial<DeviceKeyLike>[]): KeysDown =>
        keys.reduce((down, over) => deviceKeyOf("down", key(over), down).down, NO_KEYS);

    it("sends letters, Enter, Backspace, Tab, Escape, Shift and Control by the DOM's names", () => {
        for (const name of ["a", "A", "1", "Enter", "Backspace", "Tab", "Escape", "ArrowUp"]) {
            expect(sent("down", { key: name, code: name })).toEqual({
                key: { key: name, down: true },
            });
        }
        for (const name of ["Shift", "Control"]) {
            const down = pressed({ key: name, code: `${name}Left` });
            expect(sent("up", { key: name, code: `${name}Left` }, down)).toEqual({
                key: { key: name, down: false },
            });
        }
    });

    it("leaves the window its shortcuts, Command and what an input method composes", () => {
        expect(sent("down", { defaultPrevented: true })).toBeNull();
        expect(sent("down", { key: "v", metaKey: true })).toBeNull();
        expect(sent("down", { key: "Meta", code: "MetaLeft", metaKey: true })).toBeNull();
        expect(sent("up", { key: "Meta", code: "MetaLeft" })).toBeNull();
        expect(sent("down", { isComposing: true })).toBeNull();
        expect(sent("down", { key: "Process" })).toBeNull();
        expect(sent("down", { key: "Dead" })).toBeNull();
    });

    it("keeps what it sent down, and sends each one's up whatever is held then", () => {
        const down = pressed({ key: "a" });
        expect(down).toEqual(new Map([["KeyA", "a"]]));
        // Command pressed meanwhile, or the window acting on the up, keeps the up the emulator's.
        for (const over of [{ metaKey: true }, { defaultPrevented: true }, { isComposing: true }]) {
            const heard = deviceKeyOf("up", key(over), down);
            expect(heard.sent).toEqual({ key: { key: "a", down: false } });
            expect(heard.down).toEqual(NO_KEYS);
        }
    });

    it("lets a key go by the name it went down by, though Shift changed it since", () => {
        const down = pressed({ key: "a" }, { key: "Shift", code: "ShiftLeft" });
        expect(sent("up", { key: "A" }, down)).toEqual({ key: { key: "a", down: false } });
        // A held key repeats its down, its up still by the first name.
        const repeated = deviceKeyOf("down", key({ key: "A" }), down);
        expect(repeated.sent).toEqual({ key: { key: "A", down: true } });
        expect(repeated.down.get("KeyA")).toBe("a");
    });

    it("sends no up for a key it never sent down", () => {
        expect(deviceKeyOf("up", key(), NO_KEYS)).toEqual({ sent: null, down: NO_KEYS });
        const kept = pressed({ key: "v", metaKey: true });
        expect(kept).toEqual(NO_KEYS);
        expect(sent("up", { key: "v" }, kept)).toBeNull();
    });

    it("sends what Option types as text, and never Option itself", () => {
        for (const typed of ["@", "[", "]", "{", "}", "|", "\\", "€"]) {
            expect(sent("down", { key: typed, code: "KeyL", altKey: true })).toEqual({
                text: typed,
            });
            expect(pressed({ key: typed, code: "KeyL", altKey: true })).toEqual(NO_KEYS);
        }
        for (const option of ["Alt", "AltGraph"]) {
            expect(sent("down", { key: option, code: "AltLeft", altKey: true })).toBeNull();
            expect(sent("up", { key: option, code: "AltLeft" })).toBeNull();
        }
        // Option with a key that types nothing sends the key alone, as moving by a word does.
        expect(sent("down", { key: "ArrowLeft", code: "ArrowLeft", altKey: true })).toEqual({
            key: { key: "ArrowLeft", down: true },
        });
    });
});

describe("keysLetGo", () => {
    it("lets every key sent down go, by the name each went down by", () => {
        const down: KeysDown = new Map([
            ["ShiftLeft", "Shift"],
            ["KeyA", "A"],
        ]);
        expect(keysLetGo(down)).toEqual([
            { key: "Shift", down: false },
            { key: "A", down: false },
        ]);
        expect(keysLetGo(NO_KEYS)).toEqual([]);
    });
});

describe("wheelOf", () => {
    const wheel = (deltaMode: number, clientX = 200) => ({
        clientX,
        clientY: 250,
        deltaX: 1,
        deltaY: -2,
        deltaMode,
        altKey: false,
        ctrlKey: false,
        metaKey: false,
        shiftKey: false,
    });

    it("passes a scroll on where it is, all as fractions of the picture, lines and pages counted", () => {
        expect(wheelOf(wheel(0), box, same)).toEqual({ x: 0.5, y: 0.5, dx: 0.005, dy: -0.005 });
        expect(wheelOf(wheel(1), box, same)).toEqual({ x: 0.5, y: 0.5, dx: 0.2, dy: -0.2 });
        expect(wheelOf(wheel(2), box, same)).toEqual({ x: 0.5, y: 0.5, dx: 4, dy: -4 });
    });

    it("measures how far by the picture drawn, not by its box", () => {
        const drawn = { ...wheel(1, 150), clientY: 150 };
        expect(wheelOf(drawn, wide, tall)).toEqual({ x: 0.5, y: 0.5, dx: 0.2667, dy: -0.2667 });
    });

    it("passes nothing on beside the picture", () => {
        expect(wheelOf(wheel(0, 10), { ...wide, top: 250 - 150 }, tall)).toBeNull();
    });
});

describe("addedWheel", () => {
    it("adds a frame's scrolls up where the first was, rounded as each is", () => {
        const first = { x: 0.5, y: 0.5, dx: 0, dy: 0.1 };
        expect(addedWheel(null, first)).toBe(first);
        const both = addedWheel(first, { x: 0.6, y: 0.7, dx: 0.0001, dy: 0.2 });
        expect(both).toEqual({ x: 0.5, y: 0.5, dx: 0.0001, dy: 0.3 });
        expect(addedWheel(both, { x: 0.5, y: 0.5, dx: 0, dy: -0.3 })).toEqual({
            x: 0.5,
            y: 0.5,
            dx: 0.0001,
            dy: 0,
        });
    });
});

describe("leftOut", () => {
    it("is nothing for plain ASCII, the keys a US keyboard types", () => {
        expect(leftOut("Wool coat, 189 EUR!\n\t~`{}")).toBe("");
        expect(leftOutNote("plain")).toBeNull();
    });

    it("is every other character once, in the order it came", () => {
        expect(leftOut("Grüße aus Köln, 19 €")).toBe("üßö€");
        expect(leftOut("😀 ok 😀")).toBe("😀");
        expect(leftOutNote("Café")).toBe(
            "Only plain ASCII text reaches the emulator: “é” did not.",
        );
    });
});

describe("deviceStanding", () => {
    const booting = { platform: "android" as const, ready: false, windowed: false };
    const booted = { platform: "android" as const, ready: true, windowed: false };

    it("is stopped with no mark and no start under way", () => {
        expect(deviceStanding(undefined, false, false)).toBe("stopped");
        expect(deviceStanding(undefined, false, true)).toBe("stopped");
    });

    it("boots while made or booting, and while how it runs is not read", () => {
        expect(deviceStanding(undefined, true, false)).toBe("booting");
        expect(deviceStanding(booting, false, false)).toBe("booting");
        expect(deviceStanding(booted, false, null)).toBe("booting");
    });

    it("runs in the pane once booted without a window, and says so of one with a window", () => {
        expect(deviceStanding(booted, false, false)).toBe("running");
        expect(deviceStanding(booted, false, true)).toBe("windowed");
        expect(deviceStanding(booting, false, true)).toBe("windowed");
        expect(deviceStanding(undefined, true, true)).toBe("windowed");
    });

    it("says how it runs could not be read, until a read does not fail", () => {
        expect(deviceStanding(booted, false, null, true)).toBe("unread");
        expect(deviceStanding(booting, false, null, true)).toBe("unread");
        expect(deviceStanding(undefined, true, null, true)).toBe("unread");
        // Stopped needs no read, and a read that did not fail is what counts.
        expect(deviceStanding(undefined, false, null, true)).toBe("stopped");
        expect(deviceStanding(booted, false, false, false)).toBe("running");
    });
});

describe("showsPictures", () => {
    it("asks for pictures only while it runs in the pane and the window shows", () => {
        expect(showsPictures("running", true)).toBe(true);
        expect(showsPictures("running", false)).toBe(false);
        for (const standing of ["stopped", "booting", "windowed"] as const) {
            expect(showsPictures(standing, true)).toBe(false);
        }
    });
});

describe("deviceRestartTo", () => {
    it("offers the other way only for one that runs as the settings no longer say", () => {
        expect(deviceRestartTo({ running: true, windowed: true }, "pane")).toBe("pane");
        expect(deviceRestartTo({ running: true, windowed: false }, "window")).toBe("window");
        expect(deviceRestartTo({ running: true, windowed: false }, "pane")).toBeNull();
        expect(deviceRestartTo({ running: true, windowed: true }, "window")).toBeNull();
        expect(deviceRestartTo({ running: false, windowed: true }, "pane")).toBeNull();
        expect(deviceRestartTo(null, "pane")).toBeNull();
    });
});

describe("deviceAskedFor", () => {
    const show: DeviceEvent = { kind: "show", task_id: 4, session_id: 9 };

    it("opens the pane for the task on screen alone", () => {
        expect(deviceAskedFor(show, 4)).toBe(4);
        expect(deviceAskedFor(show, 5)).toBeNull();
        expect(deviceAskedFor(show, null)).toBeNull();
    });

    it("opens nothing on a picture", () => {
        const frame: DeviceEvent = { kind: "frame", task_id: 4, data: "", width: 1, height: 2 };
        expect(deviceAskedFor(frame, 4)).toBeNull();
    });
});

describe("frameOf", () => {
    it("takes the picture of the task's emulator alone, with its size", () => {
        const frame: DeviceEvent = { kind: "frame", task_id: 4, data: "J", width: 3, height: 6 };
        expect(frameOf(frame, 4)).toEqual({ data: "J", size: { width: 3, height: 6 } });
        expect(frameOf(frame, 5)).toBeNull();
        expect(frameOf({ kind: "show", task_id: 4, session_id: 1 }, 4)).toBeNull();
    });
});

describe("asksAgainAfter", () => {
    const hidden: DeviceEvent = { kind: "hidden", task_id: 4 };

    it("asks for pictures again once another window hid them, while the pane shows them", () => {
        expect(asksAgainAfter(hidden, 4, true)).toBe(true);
    });

    it("never answers its own hide, which comes once it no longer shows them", () => {
        expect(asksAgainAfter(hidden, 4, false)).toBe(false);
    });

    it("leaves another task's, and what else is said", () => {
        expect(asksAgainAfter(hidden, 5, true)).toBe(false);
        expect(asksAgainAfter({ kind: "lost", task_id: 4, reason: "reset" }, 4, true)).toBe(false);
        expect(asksAgainAfter({ kind: "show", task_id: 4, session_id: 1 }, 4, true)).toBe(false);
    });

    it("leaves a picture lost as it was", () => {
        expect(pictureLost("reset", hidden, 4)).toBe("reset");
    });
});

describe("pictureLost", () => {
    const lost = (task_id: number): DeviceEvent => ({ kind: "lost", task_id, reason: "reset" });
    const frame = (task_id: number): DeviceEvent => ({
        kind: "frame",
        task_id,
        data: "",
        width: 1080,
        height: 2400,
    });
    const show: DeviceEvent = { kind: "show", task_id: 4, session_id: 9 };

    it("says why once the core lost the task's picture, and nothing of another task's", () => {
        expect(pictureLost(null, lost(4), 4)).toBe("reset");
        expect(pictureLost(null, lost(5), 4)).toBeNull();
        expect(pictureLost("earlier", lost(4), 4)).toBe("reset");
    });

    it("is live again with the task's next picture alone", () => {
        expect(pictureLost("reset", frame(4), 4)).toBeNull();
        expect(pictureLost("reset", frame(5), 4)).toBe("reset");
        expect(pictureLost("reset", show, 4)).toBe("reset");
        expect(pictureLost(null, frame(4), 4)).toBeNull();
    });

    it("is no picture to draw, and opens no pane", () => {
        expect(frameOf(lost(4), 4)).toBeNull();
        expect(deviceAskedFor(lost(4), 4)).toBeNull();
    });

    it("is said with the core's reason, ended once", () => {
        expect(lostSaid("the link reset")).toBe("The emulator's picture stopped: the link reset.");
        expect(lostSaid("the link reset. ")).toBe(
            "The emulator's picture stopped: the link reset.",
        );
        expect(lostSaid("")).toBe("The emulator's picture stopped.");
    });
});

describe("DEVICE_WIDTH", () => {
    it("starts at a phone's width beside the conversation, within its limits", () => {
        expect(clampWidth(DEVICE_WIDTH.initial, DEVICE_WIDTH)).toBe(DEVICE_WIDTH.initial);
        expect(DEVICE_WIDTH.min).toBeLessThan(DEVICE_WIDTH.initial);
        expect(clampWidth(10, DEVICE_WIDTH)).toBe(DEVICE_WIDTH.min);
        expect(clampWidth(Number.NaN, DEVICE_WIDTH)).toBe(DEVICE_WIDTH.initial);
    });
});
