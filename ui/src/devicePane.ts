// The Device pane's logic (`DevicePane.tsx`): where on the task's Android emulator a press on
// its picture lands, which finger it is, which keys go to the emulator, as keys or as text, and
// which stay the window's, what is let go once the pane can no longer hear it lift, how a scroll
// is passed on, what text cannot reach it, how the pane stands, when its picture is no longer
// live, and when it opens by itself. Pure, so it can be tested.

import type {
    AndroidDisplay,
    DeviceEvent,
    DeviceKey,
    DeviceMark,
    DeviceState,
    DeviceTouch,
    DeviceWheel,
} from "./api/types";
import type { Box, KeyLike, WheelLike } from "./browser";
import type { WidthLimits } from "./resize";

/**
 * The pane may be dragged wide; the stylesheet keeps the conversation readable beside it. Its
 * picture keeps the emulator's shape, so a phone's is narrower than the browser's page.
 */
export const DEVICE_WIDTH: WidthLimits = { initial: 400, min: 280, max: 1600 };

/**
 * A picture's size, in its own pixels as the emulator sent it (at most the room asked for times
 * the screen's density): only its shape counts here, since it is drawn fitted to its room.
 */
export interface PictureSize {
    width: number;
    height: number;
}

/**
 * The shape the picture's room keeps until the emulator's first picture says its own: a phone
 * upright, 1080 by 2400, as most of Android Studio's phones are.
 */
export const PHONE_SHAPE: PictureSize = { width: 1080, height: 2400 };

/** The shape of a picture of `size` as one number, its width over its height. */
export function aspectOf(size: PictureSize): number {
    return size.width > 0 && size.height > 0 ? size.width / size.height : aspectOf(PHONE_SHAPE);
}

/**
 * Where the picture is drawn in its box: whole, at one scale both ways, in the middle, as
 * `object-fit: contain` draws it. A box of the picture's own shape is the picture.
 */
export function pictureIn(box: Box, picture: PictureSize): Box {
    const aspect = aspectOf(picture);
    const width = Math.min(box.width, box.height * aspect);
    const height = width / aspect;
    return {
        left: box.left + (box.width - width) / 2,
        top: box.top + (box.height - height) / 2,
        width,
        height,
    };
}

/** A point on the picture, as fractions of its width and height from its top left. */
export interface Fraction {
    x: number;
    y: number;
}

/** `part` as a fraction of `whole`, rounded to a ten-thousandth. */
function fractionOf(part: number, whole: number): number {
    return Math.round((whole > 0 ? part / whole : 0) * 10_000) / 10_000;
}

/** One fraction of the picture, rounded to a ten-thousandth and kept between 0 and 1. */
function within(part: number, whole: number): number {
    return fractionOf(Math.min(whole, Math.max(0, part)), whole);
}

/**
 * Where a point on screen is on the picture, as fractions of it; `null` beside it, where the
 * room around a picture of another shape shows. `clamped` takes a point beside it to its edge:
 * a finger that slides off the picture goes on along its edge until it lifts.
 */
export function fractionAt(
    clientX: number,
    clientY: number,
    box: Box,
    picture: PictureSize,
    clamped = false,
): Fraction | null {
    const drawn = pictureIn(box, picture);
    const x = clientX - drawn.left;
    const y = clientY - drawn.top;
    const inside = x >= 0 && y >= 0 && x <= drawn.width && y <= drawn.height;
    if (!(inside || clamped)) {
        return null;
    }
    return { x: within(x, drawn.width), y: within(y, drawn.height) };
}

/**
 * How many fingers the pane presses with at once, each in a slot of its own (0 to 8), the lowest
 * free taken by each press. The emulator's tenth, 9, is the wheel's: the core scrolls by
 * dragging a finger there (`wheelOf`).
 */
export const FINGERS = 9;

/** A pointer pressed on the picture: its slot, and where it last pressed, as fractions. */
export interface Finger extends Fraction {
    slot: number;
}

/** The fingers on the picture: each pointer pressed, by its id. */
export type Fingers = ReadonlyMap<number, Finger>;

/** No finger is on the picture. */
export const NO_FINGERS: Fingers = new Map();

/** What a pointer did on the picture, as the emulator takes it, and the fingers after it. */
export interface Touched {
    fingers: Fingers;
    touch: DeviceTouch | null;
}

/**
 * Whether a pointer's press is a finger's: a touch's and a pen's, and only the mouse's main
 * button. Its other buttons, the right one's menu and the middle one's, press nothing.
 */
export function pressesFinger(event: { pointerType: string; button: number }): boolean {
    return event.pointerType !== "mouse" || event.button === 0;
}

/**
 * What a pointer did on the picture as a finger of the emulator's: pressed on the picture, it
 * takes the lowest slot free and presses there; moved while pressed, it presses where it is
 * now, kept to the picture's edges; lifted (or taken away, `cancel`), it lets go there and frees
 * its slot. A pointer that moves without pressing, as a mouse does, is no finger: nothing is
 * sent. Pressed beside the picture, or with every slot taken, nothing is sent either, and the
 * pointer stays no finger until it presses again.
 */
export function touchOf(
    kind: "down" | "move" | "up" | "cancel",
    pointer: number,
    point: { clientX: number; clientY: number },
    where: { box: Box; picture: PictureSize },
    fingers: Fingers,
): Touched {
    const finger = fingers.get(pointer);
    const at = (clamped: boolean) =>
        fractionAt(point.clientX, point.clientY, where.box, where.picture, clamped);
    if (kind === "down") {
        const taken = [...fingers.values()].map((one) => one.slot);
        const free = [...Array(FINGERS).keys()].find((slot) => !taken.includes(slot));
        const fraction = at(false);
        if (finger !== undefined || free === undefined || fraction === null) {
            return { fingers, touch: null };
        }
        return {
            fingers: new Map([...fingers, [pointer, { slot: free, ...fraction }]]),
            touch: { id: free, ...fraction, down: true },
        };
    }
    if (finger === undefined) {
        return { fingers, touch: null };
    }
    const fraction = at(true) ?? { x: finger.x, y: finger.y };
    if (kind === "move") {
        const moved = new Map([...fingers, [pointer, { slot: finger.slot, ...fraction }]]);
        return { fingers: moved, touch: { id: finger.slot, ...fraction, down: true } };
    }
    const left = new Map(fingers);
    left.delete(pointer);
    return { fingers: left, touch: { id: finger.slot, ...fraction, down: false } };
}

/**
 * Every finger on the picture let go where it last pressed, for when the pane can no longer
 * hear it lift: the emulator stopped, or the pane went. Left down, it would hold the emulator's
 * screen pressed, and its slot.
 */
export function fingersLetGo(fingers: Fingers): DeviceTouch[] {
    return [...fingers.values()].map(({ slot, x, y }) => ({ id: slot, x, y, down: false }));
}

/**
 * Keys the emulator never gets as keys: those an input method composes, whose text comes whole
 * once composed (`device_text`); the Command key, which is the window's and means nothing on
 * Android; and Option (Alt), which on a Mac types characters: those go as text (`deviceKeyOf`).
 */
const NEVER_SENT = new Set(["Process", "Dead", "Unidentified", "Meta", "OS", "Alt", "AltGraph"]);

/** A key event, as far as the emulator needs it, and whether the window acted on it already. */
export interface DeviceKeyLike
    extends Pick<KeyLike, "key" | "code" | "altKey" | "metaKey" | "isComposing"> {
    defaultPrevented: boolean;
}

/**
 * The keys sent down to the emulator and not let go yet: by the key pressed (its `code`), the
 * name it was sent down by, which its up is sent by too, though Shift may have changed it since.
 */
export type KeysDown = ReadonlyMap<string, string>;

/** No key is down on the emulator. */
export const NO_KEYS: KeysDown = new Map();

/** What a key does on the emulator: pressed or let go, typed as text, or nothing. */
export type KeySent = { key: DeviceKey } | { text: string } | null;

/** What a key on the picture sends the emulator, and the keys down after it. */
export interface KeyHeard {
    sent: KeySent;
    down: KeysDown;
}

/**
 * A key on the picture as the emulator takes it. Down, it stays the window's when the window
 * heard it first and acted on it (`defaultPrevented`), with Command held (⌘V pastes the window's
 * own clipboard as text instead), and when it is part of what an input method composes; a
 * character typed with Option, as a Mac types @ or [ on many layouts, goes as text; everything
 * else goes down by the DOM's name for it: the letters, Enter, Backspace, Tab, the arrows,
 * Escape (Back, on Android), Shift and Control. Up, a key sent down is always let go, whatever
 * is held then, and one never sent down sends nothing.
 */
export function deviceKeyOf(kind: "down" | "up", event: DeviceKeyLike, down: KeysDown): KeyHeard {
    const pressed = event.code === "" ? event.key : event.code;
    if (kind === "up") {
        const sentAs = down.get(pressed);
        if (sentAs === undefined) {
            return { sent: null, down };
        }
        const left = new Map(down);
        left.delete(pressed);
        return { sent: { key: { key: sentAs, down: false } }, down: left };
    }
    if (event.defaultPrevented || event.isComposing || event.metaKey) {
        return { sent: null, down };
    }
    if (NEVER_SENT.has(event.key)) {
        return { sent: null, down };
    }
    if (event.altKey && [...event.key].length === 1) {
        return { sent: { text: event.key }, down };
    }
    // A key held repeats its down; its up goes by the name it was first sent down by.
    const kept = down.has(pressed) ? down : new Map([...down, [pressed, event.key]]);
    return { sent: { key: { key: event.key, down: true } }, down: kept };
}

/**
 * Every key down on the emulator let go, for when the pane can no longer hear it lift: the
 * picture or the window lost the keyboard, or the pane went. Left down, it would repeat there.
 */
export function keysLetGo(down: KeysDown): DeviceKey[] {
    return [...down.values()].map((key) => ({ key, down: false }));
}

/** How far a line and a page of the wheel scroll, in CSS pixels, as the browser's do. */
const LINE = 40;
const PAGE = 800;

/**
 * A scroll of the wheel or the trackpad on the picture as the emulator takes it, all as
 * fractions of the picture as shown: where, and how far, with the DOM's sign (a positive `dy`
 * scrolls the content down, as in a browser). Phones drop the emulator's own wheel, so the core
 * drags a finger (slot 9) that far instead. `null` beside the picture.
 */
export function wheelOf(event: WheelLike, box: Box, picture: PictureSize): DeviceWheel | null {
    const at = fractionAt(event.clientX, event.clientY, box, picture);
    if (at === null) {
        return null;
    }
    const unit = [1, LINE, PAGE][event.deltaMode] ?? 1;
    const drawn = pictureIn(box, picture);
    return {
        ...at,
        dx: fractionOf(event.deltaX * unit, drawn.width),
        dy: fractionOf(event.deltaY * unit, drawn.height),
    };
}

/**
 * The scrolls of one of the screen's frames as one, as a finger's moves are passed on at most
 * so often: where the first was, and how far all of them went.
 */
export function addedWheel(was: DeviceWheel | null, wheel: DeviceWheel): DeviceWheel {
    if (was === null) {
        return wheel;
    }
    return {
        x: was.x,
        y: was.y,
        dx: fractionOf(was.dx + wheel.dx, 1),
        dy: fractionOf(was.dy + wheel.dy, 1),
    };
}

/**
 * What of `text` does not reach the emulator, which types only plain ASCII, as a US keyboard
 * has it: each other character once, in the order it came; empty when all of it reaches it.
 */
export function leftOut(text: string): string {
    const beyond = [...text].filter((character) => (character.codePointAt(0) ?? 0) > 0x7f);
    return [...new Set(beyond)].join("");
}

/** What the pane says when text sent to the emulator did not all reach it; `null` if it did. */
export function leftOutNote(text: string): string | null {
    const out = leftOut(text);
    return out === "" ? null : `Only plain ASCII text reaches the emulator: “${out}” did not.`;
}

/** The emulator's buttons, by the key the core takes for each, in the order the pane has them. */
export type DeviceButtonKey =
    | "Power"
    | "AudioVolumeUp"
    | "AudioVolumeDown"
    | "GoBack"
    | "GoHome"
    | "AppSwitch";

/** What each of the emulator's buttons is called, on its button in the pane. */
export const DEVICE_BUTTONS: Record<DeviceButtonKey, string> = {
    Power: "Power",
    AudioVolumeUp: "Volume up",
    AudioVolumeDown: "Volume down",
    GoBack: "Back",
    GoHome: "Home",
    AppSwitch: "Recent apps",
};

/** How the pane's emulator stands, and so what the pane shows. */
export type DeviceStanding =
    /** It does not run, and no start is under way: the pane offers one. */
    | "stopped"
    /** Being made or booting, or how it runs not read yet: its picture's room is held. */
    | "booting"
    /** How it runs could not be read: the pane says why, and offers to read it again. */
    | "unread"
    /** It runs, or starts, in a window of its own, which the pane does not draw. */
    | "windowed"
    /** It has booted, without a window: its pictures are drawn and the user's input passed on. */
    | "running";

/**
 * How the task's emulator stands for the pane: from its mark in the tree (`mark`), a start from
 * this window that the tree does not show yet (`starting`), and whether it runs, or would
 * start, with a window of its own, as the core last said (`windowed`; `null` while not read,
 * and once the latest read `failed`).
 */
export function deviceStanding(
    mark: DeviceMark | undefined,
    starting: boolean,
    windowed: boolean | null,
    failed = false,
): DeviceStanding {
    if (mark === undefined && !starting) {
        return "stopped";
    }
    if (windowed === true) {
        return "windowed";
    }
    if (windowed === null && failed) {
        return "unread";
    }
    return mark?.ready === true && windowed === false ? "running" : "booting";
}

/**
 * Whether the pane asks for pictures: only while the emulator runs without a window, the pane
 * is on screen (it is, while it is drawn) and the window is not hidden. Pictures are never
 * kept, and none are made while nobody looks.
 */
export function showsPictures(standing: DeviceStanding, windowVisible: boolean): boolean {
    return standing === "running" && windowVisible;
}

/**
 * Where to start the task's emulator again so that it is shown as the settings say, when the
 * one that runs was started the other way: the setting applies to an emulator as it starts, and
 * one that runs keeps its window, or its lack of one, until then. A start again boots it
 * afresh. `null` when they agree, and for one that does not run.
 */
export function deviceRestartTo(
    state: Pick<DeviceState, "running" | "windowed"> | null,
    display: AndroidDisplay,
): AndroidDisplay | null {
    if (state === null || !state.running) {
        return null;
    }
    const runs: AndroidDisplay = state.windowed ? "window" : "pane";
    return runs === display ? null : display;
}

/**
 * The task whose Device pane opens on an agent's `show_browser` for its Android emulator: the
 * task on screen, if it is the one asked for; `null` otherwise, since the pane shows the
 * emulator of the task on screen.
 */
export function deviceAskedFor(event: DeviceEvent, shownTask: number | null): number | null {
    return event.kind === "show" && event.task_id === shownTask ? event.task_id : null;
}

/** The picture's size an event brings for `task`, with its JPEG, if it brings one. */
export function frameOf(
    event: DeviceEvent,
    task: number,
): { data: string; size: PictureSize } | null {
    if (event.kind !== "frame" || event.task_id !== task) {
        return null;
    }
    return { data: event.data, size: { width: event.width, height: event.height } };
}

/**
 * Whether a pane that shows pictures of `task`'s emulator (`showing`) asks for them again on
 * hearing `event`: another window hid it (one elsewhere, or the Mac's), which ended its pictures
 * for all. Its own hide never brings them back: it hides only once it no longer shows them.
 */
export function asksAgainAfter(event: DeviceEvent, task: number, showing: boolean): boolean {
    return showing && event.kind === "hidden" && event.task_id === task;
}

/**
 * Why the pane's picture of `task` is no longer live, after `event`: the core's reason once it
 * lost the link to the emulator for good, and nothing once a picture of it comes again; what
 * else comes, or comes of another task, leaves it as it was (`lost`).
 */
export function pictureLost(lost: string | null, event: DeviceEvent, task: number): string | null {
    if (event.task_id !== task) {
        return lost;
    }
    if (event.kind === "lost") {
        return event.reason;
    }
    return event.kind === "frame" ? null : lost;
}

/** What the pane says over a picture no longer live: that it stopped, and the core's why. */
export function lostSaid(reason: string): string {
    const why = reason.trim().replace(/\.+$/, "");
    return why === ""
        ? "The emulator's picture stopped."
        : `The emulator's picture stopped: ${why}.`;
}
