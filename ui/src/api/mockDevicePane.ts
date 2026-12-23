// The Device pane in the sample data, as the core runs it (`devices/pane.rs`): the tasks' Android
// emulators drawn as a made-up phone on a canvas, sent as JPEG pictures at the room the pane
// asks for, never larger than the phone's own screen, and only between `deviceShow` and
// `deviceHide`. The phone answers as one would: a tap on a home screen tile opens its app, with a
// ripple where the finger pressed; an app's field takes the keys and what is pasted, shows a
// keyboard whose keys type too, and filters its list, which a swipe scrolls; Back closes the
// keyboard, then the app; Home goes home; Recent apps lists those opened, newest first; Power
// turns the screen off and on; and the volume buttons show its level for a moment. As the core
// does, it types only plain ASCII, dropping the rest, and takes the wheel as a finger dragged in
// slot 9, since phones drop the emulator's wheel: a scroll is added up until it passes a tap's
// slop, so that it never taps, and one too short for that is dropped (`wheeled`). Past it, the
// core presses where the scroll started, moves 20 dp to a grip just past the slop, and only
// 50 ms later on by all of the scroll, since a real list scrolls nothing on the move that takes
// the finger over; this phone's list scrolls on every move, so here the finger presses and moves
// by all of it at once. What it says it refuses as the core does: a task whose emulator does not
// run, and one that runs in a window of its own. An agent's `show_browser` for the emulator in
// pane display opens the pane (`asked`), and `device lost` breaks the link as a reset the core
// could not mend (`lost`): the pictures end, said lost with why, until the pane shows the
// emulator again. Where there is no canvas, as in the tests, the sample screenshot stands in for
// each picture.

import type { Api } from "./client";
import type { MockDevices } from "./mockDevices";
import { refused } from "./mockDevices";
import { MOCK_SCREENSHOT } from "./mockScreenshot";
import type {
    DeviceEvent,
    DeviceKey,
    DevicePlatform,
    DeviceTouch,
    DeviceWheel,
    Viewport,
} from "./types";

/** The made-up phone's screen, in its own pixels, as a Pixel's. */
const PHONE = { width: 1080, height: 2400 };

/** Where things are on the phone's screen, in its pixels. */
const STATUS = 96;
const APP_BAR = 168;
const FIELD = { x: 48, y: STATUS + APP_BAR + 32, width: 984, height: 120 };
const LIST_TOP = FIELD.y + FIELD.height + 40;
const ITEM = 150;
const KEYBOARD_TOP = 1660;
const KEY_ROW = 185;
const KEY_WIDTH = 108;
const TILE = 168;
const TILES_TOP = 980;
const TILE_ROW = 300;
const CARD = { x: 90, top: 320, width: 900, height: 420, gap: 60 };

/** How far a finger may move and still tap, in the phone's pixels. */
const SLOP = 36;

/** How long a ripple and the volume's level are drawn, in milliseconds. */
const RIPPLE_MS = 400;
const VOLUME_MS = 1500;

/** The slot of the finger the wheel drags, and how long after its last scroll it lifts. */
const WHEEL_FINGER = 9;
const WHEEL_LIFT_MS = 150;

/**
 * How far a scroll goes, in the phone's pixels, before the wheel's finger presses: past a tap's
 * slop, with a margin, as the core goes past Android's 8 dp, so that a drag never taps.
 */
const WHEEL_SLOP = SLOP + 12;

/** The keyboard's rows, the last its space bar; `⌫` deletes. */
const KEY_ROWS = ["qwertyuiop", "asdfghjkl", "zxcvbnm⌫", " "];

interface App {
    id: string;
    name: string;
    colour: string;
    hint: string;
    items: string[];
}

/** The phone's apps, on its home screen in this order: the task's own shop first. */
const APPS: App[] = [
    {
        id: "shop",
        name: "Shop",
        colour: "#0f766e",
        hint: "Search products",
        items: [
            "Linen shirt: 49 €",
            "Canvas tote: 25 €",
            "Wool beanie: 19 €",
            "Rain jacket: 129 €",
            "Leather belt: 39 €",
            "Cotton socks: 9 €",
            "Denim jeans: 79 €",
            "Silk scarf: 59 €",
            "Trail shoes: 119 €",
            "Sun hat: 29 €",
            "Wool coat: 189 €",
            "Gym bag: 45 €",
        ],
    },
    {
        id: "notes",
        name: "Notes",
        colour: "#ca8a04",
        hint: "Write a note",
        items: ["Groceries", "Ideas for the shop", "Call the bakery", "Book the train"],
    },
    {
        id: "settings",
        name: "Settings",
        colour: "#475569",
        hint: "Search settings",
        items: ["Network & internet", "Connected devices", "Apps", "Battery", "Display"],
    },
    {
        id: "messages",
        name: "Messages",
        colour: "#2563eb",
        hint: "Search conversations",
        items: ["Ada: see you at nine", "Grace: the build is green", "Linus: merged"],
    },
    { id: "camera", name: "Camera", colour: "#be123c", hint: "Search photos", items: [] },
    { id: "maps", name: "Maps", colour: "#15803d", hint: "Search here", items: ["Home", "Work"] },
    { id: "clock", name: "Clock", colour: "#7c3aed", hint: "Add a city", items: ["Berlin"] },
    { id: "files", name: "Files", colour: "#b45309", hint: "Search files", items: ["Download"] },
];

type View = "home" | "app" | "recents";

/** A finger on the phone: where it is now and where it pressed, in its pixels. */
interface Finger {
    x: number;
    y: number;
    startX: number;
    startY: number;
}

/** A scroll before the wheel's finger presses: where it started, and how far it has gone. */
interface Scroll {
    x: number;
    y: number;
    dx: number;
    dy: number;
}

/** What a sample emulator shows, kept while it runs, whether or not its pane is on screen. */
export interface Phone {
    view: View;
    app: App | null;
    /** The apps opened, newest first. */
    recents: App[];
    on: boolean;
    volume: number;
    volumeUntil: number;
    /** What was typed into each app's field. */
    typed: Map<string, string>;
    /** Whether the open app's field has the keyboard. */
    focused: boolean;
    scroll: number;
    ripple: { x: number; y: number; at: number } | null;
    fingers: Map<number, Finger>;
    /** The wheel's scroll added up, while it is too short for its finger to press. */
    wheel: Scroll | null;
}

export function newPhone(): Phone {
    return {
        view: "home",
        app: null,
        recents: [],
        on: true,
        volume: 7,
        volumeUntil: 0,
        typed: new Map(),
        focused: false,
        scroll: 0,
        ripple: null,
        fingers: new Map(),
        wheel: null,
    };
}

/** What the open app's list shows: its items with what was typed in them. */
function listed(phone: Phone): string[] {
    const app = phone.app;
    if (app === null) {
        return [];
    }
    const typed = (phone.typed.get(app.id) ?? "").toLowerCase();
    return app.items.filter((item) => item.toLowerCase().includes(typed));
}

/** How far the open app's list scrolls at most. */
function mostScroll(phone: Phone): number {
    const bottom = phone.focused ? KEYBOARD_TOP : PHONE.height;
    return Math.max(0, listed(phone).length * ITEM - (bottom - LIST_TOP));
}

function scrolled(phone: Phone, by: number) {
    phone.scroll = Math.min(mostScroll(phone), Math.max(0, phone.scroll + by));
}

/** Where tile `at` of the home screen is drawn: four across. */
function tileAt(at: number): { x: number; y: number } {
    const cell = PHONE.width / 4;
    return {
        x: (at % 4) * cell + (cell - TILE) / 2,
        y: TILES_TOP + Math.floor(at / 4) * TILE_ROW,
    };
}

/** Where recent app `at`'s card is drawn: stacked, the newest on top. */
function cardAt(at: number): { x: number; y: number } {
    return { x: CARD.x, y: CARD.top + at * (CARD.height + CARD.gap) };
}

function inside(point: { x: number; y: number }, x: number, y: number, w: number, h: number) {
    return point.x >= x && point.x <= x + w && point.y >= y && point.y <= y + h;
}

/** The key of the drawn keyboard at a point, if any. */
function keyAt(point: { x: number; y: number }): string | null {
    const row = Math.floor((point.y - KEYBOARD_TOP) / KEY_ROW);
    const keys = KEY_ROWS[row];
    if (point.y < KEYBOARD_TOP || keys === undefined) {
        return null;
    }
    if (keys === " ") {
        return " ";
    }
    const offset = (PHONE.width - keys.length * KEY_WIDTH) / 2;
    return [...keys][Math.floor((point.x - offset) / KEY_WIDTH)] ?? null;
}

function opened(phone: Phone, app: App) {
    phone.app = app;
    phone.view = "app";
    phone.recents = [app, ...phone.recents.filter((one) => one !== app)].slice(0, 4);
    phone.scroll = 0;
    phone.focused = false;
}

function home(phone: Phone) {
    phone.view = "home";
    phone.focused = false;
}

/** Back, as Android goes: the keyboard closes first, then the app or the list of recents. */
function back(phone: Phone) {
    if (phone.focused) {
        phone.focused = false;
    } else if (phone.view !== "home") {
        home(phone);
    }
}

/** Recent apps, or back to the latest of them from there. */
function recents(phone: Phone) {
    const latest = phone.recents[0];
    if (phone.view !== "recents") {
        phone.view = "recents";
        phone.focused = false;
    } else if (latest) {
        opened(phone, latest);
    } else {
        home(phone);
    }
}

/** Text typed into the open app's field, which takes the keyboard; nothing elsewhere. */
function typedInto(phone: Phone, text: string) {
    const app = phone.app;
    if (phone.view !== "app" || app === null) {
        return;
    }
    phone.focused = true;
    const was = phone.typed.get(app.id) ?? "";
    phone.typed.set(app.id, text === "⌫" ? was.slice(0, -1) : was + text);
    phone.scroll = 0;
}

/**
 * Text sent to the phone, typed as the emulator types it, on a US keyboard: plain ASCII alone,
 * the rest dropped; nothing at all when none of it is.
 */
function typedText(phone: Phone, text: string) {
    const ascii = [...text].filter((character) => (character.codePointAt(0) ?? 0) <= 0x7f);
    if (ascii.length > 0) {
        typedInto(phone, ascii.join(""));
    }
}

/** What a tap does in the open app: its keyboard, its field, its back arrow. */
function tappedInApp(phone: Phone, point: { x: number; y: number }) {
    const key = phone.focused ? keyAt(point) : null;
    if (key !== null) {
        typedInto(phone, key);
    } else if (inside(point, FIELD.x, FIELD.y, FIELD.width, FIELD.height)) {
        phone.focused = true;
    } else if (inside(point, 0, STATUS, APP_BAR, APP_BAR)) {
        back(phone);
    }
}

function tapped(phone: Phone, point: { x: number; y: number }) {
    if (phone.view === "app") {
        tappedInApp(phone, point);
        return;
    }
    if (phone.view === "home") {
        const app = APPS.find((_, at) => inside(point, tileAt(at).x, tileAt(at).y, TILE, TILE));
        if (app) {
            opened(phone, app);
        }
        return;
    }
    const card = phone.recents.find((_, at) =>
        inside(point, cardAt(at).x, cardAt(at).y, CARD.width, CARD.height),
    );
    if (card) {
        opened(phone, card);
    } else {
        home(phone);
    }
}

/** What a finger does: pressed, it ripples; moved in an app, it scrolls; lifted in place, it taps. */
export function touched(phone: Phone, input: DeviceTouch) {
    const point = { x: input.x * PHONE.width, y: input.y * PHONE.height };
    const finger = phone.fingers.get(input.id);
    if (finger === undefined) {
        if (input.down) {
            phone.fingers.set(input.id, { ...point, startX: point.x, startY: point.y });
            phone.ripple = { ...point, at: Date.now() };
        }
        return;
    }
    if (phone.view === "app") {
        scrolled(phone, finger.y - point.y);
    }
    finger.x = point.x;
    finger.y = point.y;
    if (input.down) {
        return;
    }
    phone.fingers.delete(input.id);
    if (Math.hypot(point.x - finger.startX, point.y - finger.startY) < SLOP) {
        tapped(phone, point);
    }
}

/**
 * A scroll, as the core passes it on: added up until it goes past `WHEEL_SLOP`, then the
 * wheel's finger pressed where it started and dragged by all of it, against it (up for content
 * to come up from below), and by each scroll after while it is held. The core first holds the
 * finger 50 ms at a grip just past the slop, which a real list needs; this phone's list scrolls
 * from the first move, so here the finger goes all the way at once.
 */
export function wheeled(phone: Phone, input: DeviceWheel) {
    const held = phone.fingers.get(WHEEL_FINGER);
    if (held) {
        const x = edged(held.x / PHONE.width - input.dx);
        const y = edged(held.y / PHONE.height - input.dy);
        touched(phone, { id: WHEEL_FINGER, x, y, down: true });
        return;
    }
    const was = phone.wheel ?? { x: input.x, y: input.y, dx: 0, dy: 0 };
    const total = { ...was, dx: was.dx + input.dx, dy: was.dy + input.dy };
    if (Math.hypot(total.dx * PHONE.width, total.dy * PHONE.height) <= WHEEL_SLOP) {
        phone.wheel = total;
        return;
    }
    phone.wheel = null;
    touched(phone, { id: WHEEL_FINGER, x: total.x, y: total.y, down: true });
    const to = { x: edged(total.x - total.dx), y: edged(total.y - total.dy) };
    touched(phone, { id: WHEEL_FINGER, ...to, down: true });
}

/**
 * The scroll is over: the wheel's finger lifts where it was dragged to, and a scroll too short
 * to press it is dropped. Whether there was a finger to lift.
 */
export function wheelEnded(phone: Phone): boolean {
    phone.wheel = null;
    const held = phone.fingers.get(WHEEL_FINGER);
    if (held === undefined) {
        return false;
    }
    const at = { x: held.x / PHONE.width, y: held.y / PHONE.height };
    touched(phone, { id: WHEEL_FINGER, ...at, down: false });
    return true;
}

/** The volume a step up or down, shown for a moment. */
function volumed(phone: Phone, by: number) {
    phone.volume = Math.min(15, Math.max(0, phone.volume + by));
    phone.volumeUntil = Date.now() + VOLUME_MS;
}

/** What each key does that is not text, while the screen is on. */
const KEYS: Record<string, (phone: Phone) => void> = {
    GoBack: back,
    Escape: back,
    GoHome: home,
    AppSwitch: recents,
    Backspace: (phone) => typedInto(phone, "⌫"),
    Enter: (phone) => {
        phone.focused = false;
    },
};

/** What a key does, pressed: the buttons, the keys above, or a letter typed. */
function keyed(phone: Phone, input: DeviceKey) {
    if (!input.down) {
        return;
    }
    if (input.key === "Power") {
        phone.on = !phone.on;
        return;
    }
    if (input.key === "AudioVolumeUp" || input.key === "AudioVolumeDown") {
        volumed(phone, input.key === "AudioVolumeUp" ? 1 : -1);
        return;
    }
    const act = phone.on ? KEYS[input.key] : undefined;
    if (act) {
        act(phone);
    } else if (phone.on && [...input.key].length === 1) {
        typedText(phone, input.key);
    }
}

/** Whether a picture drawn now would differ from one drawn a moment later. */
function moving(phone: Phone): boolean {
    const now = Date.now();
    const rippling = phone.ripple !== null && now - phone.ripple.at < RIPPLE_MS;
    return rippling || now < phone.volumeUntil;
}

/** The sample tasks' emulators in the Device pane, kept as the core keeps them. */
export class MockDevicePane {
    private phones = new Map<number, Phone>();
    private shown = new Map<number, Viewport>();
    private listeners = new Set<(event: DeviceEvent) => void>();
    private redraws = new Map<number, ReturnType<typeof setTimeout>>();
    private wheelLifts = new Map<number, ReturnType<typeof setTimeout>>();

    constructor(private devices: MockDevices) {}

    listen(listener: (event: DeviceEvent) => void): () => void {
        this.listeners.add(listener);
        return () => this.listeners.delete(listener);
    }

    private emit(event: DeviceEvent) {
        for (const listener of this.listeners) {
            listener(event);
        }
    }

    /** An agent's `show_browser` asked for the task's emulator, in pane display. */
    asked(task: number, session: number) {
        this.emit({ kind: "show", task_id: task, session_id: session });
    }

    /**
     * The link to the task's emulator broke and could not be mended, as the core says it: its
     * pictures end, said lost with why, until its pane shows it again.
     */
    lost(task: number, reason: string) {
        this.shown.delete(task);
        clearTimeout(this.redraws.get(task));
        this.redraws.delete(task);
        this.emit({ kind: "lost", task_id: task, reason });
    }

    /** The task's device stopped: what its emulator showed goes, and no picture comes. */
    stopped(task: number, platform: DevicePlatform) {
        if (platform !== "android") {
            return;
        }
        this.phones.delete(task);
        this.shown.delete(task);
        clearTimeout(this.redraws.get(task));
        this.redraws.delete(task);
        clearTimeout(this.wheelLifts.get(task));
        this.wheelLifts.delete(task);
    }

    /** The task's phone, refused as the core refuses it: one that does not run, or windowed. */
    private phone(id: number): Phone {
        const task = this.devices.task(id);
        const state = this.devices.state(id, "android");
        if (!state.running) {
            throw refused(task, "android", "it is not running: start it first");
        }
        if (state.windowed) {
            throw refused(
                task,
                "android",
                "it runs in a window of its own, which the pane does not draw: start it again in the pane",
            );
        }
        const known = this.phones.get(id);
        if (known) {
            return known;
        }
        const phone = newPhone();
        this.phones.set(id, phone);
        return phone;
    }

    show(id: number, viewport: Viewport) {
        const phone = this.phone(id);
        this.shown.set(id, viewport);
        this.draw(id, phone);
    }

    /**
     * Ends the pictures of the task's emulator, and says so once there were some, as the core
     * does: a pane in another window that still shows it asks for them again.
     */
    hide(id: number) {
        this.devices.task(id);
        if (this.shown.delete(id)) {
            this.emit({ kind: "hidden", task_id: id });
        }
    }

    /** Acts on the task's phone, then draws it again if its pane is on screen. */
    act(id: number, acting: (phone: Phone) => void) {
        const phone = this.phone(id);
        acting(phone);
        this.draw(id, phone);
    }

    touch(id: number, input: DeviceTouch) {
        this.act(id, (phone) => phone.on && touched(phone, input));
    }

    key(id: number, input: DeviceKey) {
        this.act(id, (phone) => keyed(phone, input));
    }

    text(id: number, text: string) {
        this.act(id, (phone) => phone.on && typedText(phone, text));
    }

    /** A scroll, as the core passes it on (`wheeled`), ended `WHEEL_LIFT_MS` after the last. */
    wheel(id: number, input: DeviceWheel) {
        this.act(id, (phone) => phone.on && wheeled(phone, input));
        clearTimeout(this.wheelLifts.get(id));
        this.wheelLifts.set(
            id,
            setTimeout(() => this.wheelLifted(id), WHEEL_LIFT_MS),
        );
    }

    /** The scroll ended, if the emulator still runs: drawn again if a finger lifted. */
    private wheelLifted(id: number) {
        this.wheelLifts.delete(id);
        const phone = this.phones.get(id);
        if (phone && wheelEnded(phone)) {
            this.draw(id, phone);
        }
    }

    /**
     * Sends a picture of the phone at the room its pane gives, if the pane is on screen, and
     * again while a ripple fades or the volume shows.
     */
    private draw(id: number, phone: Phone) {
        const viewport = this.shown.get(id);
        if (viewport === undefined) {
            return;
        }
        const size = pictureSize(viewport);
        const data = painted(phone, size) ?? MOCK_SCREENSHOT;
        this.emit({ kind: "frame", task_id: id, data, ...size });
        clearTimeout(this.redraws.get(id));
        if (moving(phone)) {
            this.redraws.set(
                id,
                setTimeout(() => this.draw(id, phone), 60),
            );
        }
    }
}

/** A fraction of the phone's screen kept to it: a finger dragged off it stays at its edge. */
function edged(fraction: number): number {
    return Math.min(1, Math.max(0, fraction));
}

/**
 * The picture's size for a pane's room, in its own pixels: the phone whole, at the screen's
 * density, and never larger than its own screen.
 */
function pictureSize(viewport: Viewport): { width: number; height: number } {
    const scale = Math.max(1, viewport.scale);
    const fit = Math.min(
        1,
        (viewport.width * scale) / PHONE.width,
        (viewport.height * scale) / PHONE.height,
    );
    return {
        width: Math.max(1, Math.round(PHONE.width * fit)),
        height: Math.max(1, Math.round(PHONE.height * fit)),
    };
}

/** A picture of the phone as a JPEG in base64; `null` where there is no canvas. */
function painted(phone: Phone, size: { width: number; height: number }): string | null {
    const canvas = typeof document === "undefined" ? null : document.createElement("canvas");
    const context = canvas?.getContext("2d");
    if (!(canvas && context)) {
        return null;
    }
    canvas.width = size.width;
    canvas.height = size.height;
    context.scale(size.width / PHONE.width, size.height / PHONE.height);
    screenPainted(context, phone);
    return canvas.toDataURL("image/jpeg", 0.85).split(",")[1] ?? null;
}

function screenPainted(context: CanvasRenderingContext2D, phone: Phone) {
    context.fillStyle = "#000000";
    context.fillRect(0, 0, PHONE.width, PHONE.height);
    if (!phone.on) {
        return;
    }
    if (phone.view === "home") {
        homePainted(context);
    } else if (phone.view === "app" && phone.app) {
        appPainted(context, phone, phone.app);
    } else {
        recentsPainted(context, phone);
    }
    if (Date.now() < phone.volumeUntil) {
        volumePainted(context, phone.volume);
    }
    ripplePainted(context, phone);
}

/** The time in the status bar, and the battery and signal at its right, on any background. */
function statusPainted(context: CanvasRenderingContext2D, colour: string) {
    context.fillStyle = colour;
    context.font = "500 42px sans-serif";
    context.textBaseline = "middle";
    const now = new Date();
    const time = `${now.getHours()}:${String(now.getMinutes()).padStart(2, "0")}`;
    context.fillText(time, 60, STATUS / 2 + 6);
    context.fillRect(PHONE.width - 120, 34, 60, 30);
    context.fillRect(PHONE.width - 58, 42, 6, 14);
    for (const [at, height] of [12, 20, 28, 36].entries()) {
        context.fillRect(PHONE.width - 220 + at * 18, 66 - height, 12, height);
    }
}

function homePainted(context: CanvasRenderingContext2D) {
    const sky = context.createLinearGradient(0, 0, 0, PHONE.height);
    sky.addColorStop(0, "#134e4a");
    sky.addColorStop(1, "#312e81");
    context.fillStyle = sky;
    context.fillRect(0, 0, PHONE.width, PHONE.height);
    statusPainted(context, "#ffffff");
    const now = new Date();
    context.fillStyle = "#ffffff";
    context.textAlign = "center";
    context.font = "300 200px sans-serif";
    context.fillText(`${now.getHours()}:${String(now.getMinutes()).padStart(2, "0")}`, 540, 420);
    context.font = "48px sans-serif";
    context.fillText(now.toDateString(), 540, 560);
    for (const [at, app] of APPS.entries()) {
        const { x, y } = tileAt(at);
        context.fillStyle = app.colour;
        rounded(context, x, y, TILE, TILE, 44);
        context.fill();
        context.fillStyle = "#ffffff";
        context.font = "bold 84px sans-serif";
        context.fillText(app.name.charAt(0), x + TILE / 2, y + TILE / 2 + 4);
        context.font = "38px sans-serif";
        context.fillText(app.name, x + TILE / 2, y + TILE + 52);
    }
    context.fillStyle = "rgba(255, 255, 255, 0.9)";
    rounded(context, 60, 2050, 960, 140, 70);
    context.fill();
    context.fillStyle = "#475569";
    context.textAlign = "left";
    context.font = "44px sans-serif";
    context.fillText("Search", 130, 2122);
    context.textAlign = "start";
}

function appPainted(context: CanvasRenderingContext2D, phone: Phone, app: App) {
    context.fillStyle = "#ffffff";
    context.fillRect(0, 0, PHONE.width, PHONE.height);
    context.fillStyle = app.colour;
    context.fillRect(0, 0, PHONE.width, STATUS + APP_BAR);
    statusPainted(context, "#ffffff");
    context.fillStyle = "#ffffff";
    context.textBaseline = "middle";
    context.font = "bold 60px sans-serif";
    context.fillText("←", 50, STATUS + APP_BAR / 2);
    context.font = "500 56px sans-serif";
    context.fillText(app.name, 170, STATUS + APP_BAR / 2);
    fieldPainted(context, phone, app);
    listPainted(context, phone);
    if (phone.focused) {
        keyboardPainted(context);
    }
}

function fieldPainted(context: CanvasRenderingContext2D, phone: Phone, app: App) {
    const typed = phone.typed.get(app.id) ?? "";
    context.fillStyle = "#f1f5f9";
    rounded(context, FIELD.x, FIELD.y, FIELD.width, FIELD.height, 60);
    context.fill();
    if (phone.focused) {
        context.strokeStyle = app.colour;
        context.lineWidth = 6;
        context.stroke();
    }
    context.fillStyle = typed ? "#0f172a" : "#64748b";
    context.font = "46px sans-serif";
    const shown = typed || app.hint;
    context.fillText(shown, FIELD.x + 50, FIELD.y + FIELD.height / 2);
    if (phone.focused) {
        const end = FIELD.x + 50 + (typed ? context.measureText(typed).width : 0) + 4;
        context.fillStyle = app.colour;
        context.fillRect(end, FIELD.y + 30, 5, FIELD.height - 60);
    }
}

function listPainted(context: CanvasRenderingContext2D, phone: Phone) {
    const items = listed(phone);
    const bottom = phone.focused ? KEYBOARD_TOP : PHONE.height;
    context.save();
    context.beginPath();
    context.rect(0, LIST_TOP, PHONE.width, bottom - LIST_TOP);
    context.clip();
    context.font = "48px sans-serif";
    for (const [at, item] of items.entries()) {
        const y = LIST_TOP + at * ITEM - phone.scroll;
        context.fillStyle = "#e2e8f0";
        context.fillRect(60, y + ITEM - 2, PHONE.width - 120, 2);
        context.fillStyle = "#0f172a";
        context.fillText(item, 60, y + ITEM / 2);
    }
    if (items.length === 0) {
        context.fillStyle = "#64748b";
        context.fillText("Nothing here", 60, LIST_TOP + ITEM / 2);
    }
    context.restore();
}

function keyboardPainted(context: CanvasRenderingContext2D) {
    context.fillStyle = "#e2e8f0";
    context.fillRect(0, KEYBOARD_TOP, PHONE.width, PHONE.height - KEYBOARD_TOP);
    context.textAlign = "center";
    context.font = "52px sans-serif";
    for (const [row, keys] of KEY_ROWS.entries()) {
        const y = KEYBOARD_TOP + row * KEY_ROW + 20;
        if (keys === " ") {
            context.fillStyle = "#ffffff";
            rounded(context, 240, y, 600, KEY_ROW - 40, 20);
            context.fill();
            continue;
        }
        const offset = (PHONE.width - keys.length * KEY_WIDTH) / 2;
        for (const [at, key] of [...keys].entries()) {
            const x = offset + at * KEY_WIDTH;
            context.fillStyle = "#ffffff";
            rounded(context, x + 6, y, KEY_WIDTH - 12, KEY_ROW - 40, 16);
            context.fill();
            context.fillStyle = "#0f172a";
            context.fillText(key, x + KEY_WIDTH / 2, y + (KEY_ROW - 40) / 2);
        }
    }
    context.textAlign = "start";
}

function recentsPainted(context: CanvasRenderingContext2D, phone: Phone) {
    context.fillStyle = "#1e293b";
    context.fillRect(0, 0, PHONE.width, PHONE.height);
    statusPainted(context, "#ffffff");
    context.textBaseline = "middle";
    if (phone.recents.length === 0) {
        context.fillStyle = "#cbd5e1";
        context.textAlign = "center";
        context.font = "48px sans-serif";
        context.fillText("No recent items", PHONE.width / 2, PHONE.height / 2);
        context.textAlign = "start";
        return;
    }
    for (const [at, app] of phone.recents.entries()) {
        const { x, y } = cardAt(at);
        context.fillStyle = "#ffffff";
        rounded(context, x, y, CARD.width, CARD.height, 40);
        context.fill();
        context.fillStyle = app.colour;
        rounded(context, x, y, CARD.width, 120, 40);
        context.fill();
        context.fillStyle = "#ffffff";
        context.font = "500 50px sans-serif";
        context.fillText(app.name, x + 50, y + 62);
    }
}

function volumePainted(context: CanvasRenderingContext2D, volume: number) {
    const x = PHONE.width - 130;
    const top = 600;
    const height = 700;
    context.fillStyle = "rgba(15, 23, 42, 0.85)";
    rounded(context, x, top, 80, height, 40);
    context.fill();
    const filled = (height - 40) * (volume / 15);
    context.fillStyle = "#99f6e4";
    rounded(context, x + 20, top + height - 20 - filled, 40, filled, 20);
    context.fill();
}

function ripplePainted(context: CanvasRenderingContext2D, phone: Phone) {
    const ripple = phone.ripple;
    const age = ripple ? Date.now() - ripple.at : RIPPLE_MS;
    if (!ripple || age >= RIPPLE_MS) {
        return;
    }
    const grown = age / RIPPLE_MS;
    context.fillStyle = `rgba(148, 163, 184, ${0.45 * (1 - grown)})`;
    context.beginPath();
    context.arc(ripple.x, ripple.y, 40 + 120 * grown, 0, Math.PI * 2);
    context.fill();
}

/** A rounded rectangle's path. */
function rounded(
    context: CanvasRenderingContext2D,
    x: number,
    y: number,
    width: number,
    height: number,
    radius: number,
) {
    context.beginPath();
    context.roundRect(x, y, width, Math.max(0, height), Math.min(radius, height / 2));
}

export type DevicePaneApi = Pick<
    Api,
    | "deviceShow"
    | "deviceHide"
    | "deviceTouch"
    | "deviceKey"
    | "deviceText"
    | "deviceWheel"
    | "onDeviceEvent"
>;

export function devicePaneApi(pane: MockDevicePane): DevicePaneApi {
    return {
        deviceShow: async (id, viewport) => pane.show(id, viewport),
        deviceHide: async (id) => pane.hide(id),
        deviceTouch: async (id, input) => pane.touch(id, input),
        deviceKey: async (id, input) => pane.key(id, input),
        deviceText: async (id, text) => pane.text(id, text),
        deviceWheel: async (id, input) => pane.wheel(id, input),
        onDeviceEvent: async (listener) => pane.listen(listener),
    };
}
